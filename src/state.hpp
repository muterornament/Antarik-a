#pragma once
#include "navigation.hpp"
#include <filesystem>
#include <fstream>
#include <sstream>
#include <vector>
#include <system_error>
#ifdef _WIN32
#ifndef NOMINMAX
#define NOMINMAX
#endif
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#include <windows.h>
#endif

namespace antariksa {
constexpr size_t MAX_BOOKMARKS=100, MAX_HISTORY=200, MAX_SESSION=12;
constexpr size_t MAX_STATE_BYTES=4*1024*1024;
struct PageRecord { std::string url,title; };
struct State {
    bool remember_history=false;
    bool restore_session=false;
    std::string memory="ultra";
    int crawl_pages=12;
    std::vector<PageRecord> bookmarks,history,session;
};
inline std::string title_text(std::string title){
    for(auto& c:title)if(static_cast<unsigned char>(c)<32||c==127)c=' ';
    if(title.size()>256){
        // Keep a UTF-8 code point boundary when truncating.
        size_t end=256;
        while(end>0&&(static_cast<unsigned char>(title[end])&0xc0)==0x80)--end;
        title.resize(end);
    }
    return title;
}
inline bool add_record(std::vector<PageRecord>& items,PageRecord record,size_t cap){
    if(!persistable(record.url)||cap==0)return false;
    record.title=title_text(std::move(record.title));
    items.erase(std::remove_if(items.begin(),items.end(),[&](const auto& p){return p.url==record.url;}),items.end());
    items.insert(items.begin(),std::move(record));
    if(items.size()>cap)items.resize(cap);
    return true;
}
inline bool toggle_bookmark(State& s,PageRecord record){
    auto i=std::find_if(s.bookmarks.begin(),s.bookmarks.end(),[&](const auto& p){return p.url==record.url;});
    if(i!=s.bookmarks.end()){s.bookmarks.erase(i);return false;}
    return add_record(s.bookmarks,std::move(record),MAX_BOOKMARKS);
}
inline int hex_digit(char c){
    if(c>='0'&&c<='9')return c-'0';
    if(c>='a'&&c<='f')return 10+c-'a';
    if(c>='A'&&c<='F')return 10+c-'A';
    return -1;
}
inline bool unpercent(std::string_view s,std::string& out){
    out.clear();
    for(size_t i=0;i<s.size();++i){
        if(s[i]=='%'){
            if(i+2>=s.size())return false;
            int a=hex_digit(s[i+1]),b=hex_digit(s[i+2]);if(a<0||b<0)return false;
            out+=static_cast<char>(a*16+b);i+=2;
        }else out+=s[i];
    }
    return out.find('\0')==std::string::npos;
}
inline bool memory_valid(std::string_view s){return s=="ultra"||s=="low"||s=="balanced";}
inline bool crawl_valid(int n){return n==12||n==50||n==100;}
inline void append_decoded(std::vector<PageRecord>& items,std::string_view field,size_t cap){
    auto tab=field.find('\t');if(tab==std::string_view::npos||items.size()>=cap)return;
    PageRecord p;
    if(!unpercent(field.substr(0,tab),p.url)||!unpercent(field.substr(tab+1),p.title)||!persistable(p.url))return;
    p.title=title_text(std::move(p.title));
    if(std::none_of(items.begin(),items.end(),[&](const auto& a){return a.url==p.url;}))items.push_back(std::move(p));
}
inline State load_state(const std::filesystem::path& path){
    State state; std::error_code ec;
    auto size=std::filesystem::file_size(path,ec);if(ec||size>MAX_STATE_BYTES)return state;
    std::ifstream file(path,std::ios::binary);std::string line;
    if(!std::getline(file,line)||line!="ANTARIKSA_STATE_1")return state;
    size_t bytes=line.size()+1;
    while(std::getline(file,line)){
        bytes+=line.size()+1;if(bytes>MAX_STATE_BYTES)return State{};
        if(line.size()>8192)continue;
        auto tab=line.find('\t');if(tab==std::string::npos)continue;
        auto kind=line.substr(0,tab);auto field=std::string_view(line).substr(tab+1);
        if(kind=="history")append_decoded(state.history,field,MAX_HISTORY);
        else if(kind=="bookmark")append_decoded(state.bookmarks,field,MAX_BOOKMARKS);
        else if(kind=="session")append_decoded(state.session,field,MAX_SESSION);
        else if(kind=="remember_history")state.remember_history=field=="1";
        else if(kind=="restore_session")state.restore_session=field=="1";
        else if(kind=="memory"&&memory_valid(field))state.memory=field;
        else if(kind=="crawl_pages"){
            if(field=="12")state.crawl_pages=12;
            else if(field=="50")state.crawl_pages=50;
            else if(field=="100")state.crawl_pages=100;
        }
    }
    if(!state.remember_history)state.history.clear();
    if(!state.restore_session)state.session.clear();
    return state;
}
inline bool save_state(const std::filesystem::path& path,const State& state){
    auto temp=path;temp+=".tmp";
    std::ofstream file(temp,std::ios::binary|std::ios::trunc);
    if(!file)return false;
    file<<"ANTARIKSA_STATE_1\nremember_history\t"<<state.remember_history
        <<"\nrestore_session\t"<<state.restore_session<<"\nmemory\t"<<(memory_valid(state.memory)?state.memory:"ultra")
        <<"\ncrawl_pages\t"<<(crawl_valid(state.crawl_pages)?state.crawl_pages:12)<<'\n';
    auto write=[&](const char* tag,const std::vector<PageRecord>& rows,size_t cap){
        size_t n=0;
        for(auto& row:rows){
            if(n>=cap)break;
            if(!persistable(row.url))continue;
            file<<tag<<'\t'<<percent(row.url)<<'\t'<<percent(title_text(row.title))<<'\n';++n;
        }
    };
    write("bookmark",state.bookmarks,MAX_BOOKMARKS);
    if(state.remember_history)write("history",state.history,MAX_HISTORY);
    if(state.restore_session)write("session",state.session,MAX_SESSION);
    file.close();
    if(!file){std::error_code ec;std::filesystem::remove(temp,ec);return false;}
#ifdef _WIN32
    if(!MoveFileExW(temp.c_str(),path.c_str(),MOVEFILE_REPLACE_EXISTING|MOVEFILE_WRITE_THROUGH)){
        std::error_code ec;std::filesystem::remove(temp,ec);return false;
    }
#else
    std::error_code ec;std::filesystem::rename(temp,path,ec);
    if(ec){std::filesystem::remove(temp,ec);return false;}
#endif
    return true;
}
}
