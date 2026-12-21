#pragma once
#include <algorithm>
#include <cctype>
#include <string>
#include <string_view>
#include <vector>

namespace antariksa::reader {
constexpr size_t body_limit=512*1024, text_limit=128*1024, link_limit=160, heading_limit=64;
struct Link { std::string target,label; };
struct Heading { unsigned level; size_t offset; std::string label; };
struct Document { std::string title,text; std::vector<Link> links; std::vector<Heading> headings; bool truncated=false; };
inline std::string lower(std::string_view s){
    std::string r(s);for(char& c:r)c=static_cast<char>(std::tolower(static_cast<unsigned char>(c)));return r;
}
inline bool space(char c){return std::isspace(static_cast<unsigned char>(c))!=0;}
inline void scalar(std::string& out,unsigned cp) {
    if(!cp||cp>0x10ffff||(cp>=0xd800&&cp<=0xdfff))cp=0xfffd;
    if(cp<128)out+=static_cast<char>(cp);
    else if(cp<2048){out+=char(0xc0|(cp>>6));out+=char(0x80|(cp&63));}
    else if(cp<65536){out+=char(0xe0|(cp>>12));out+=char(0x80|((cp>>6)&63));out+=char(0x80|(cp&63));}
    else {out+=char(0xf0|(cp>>18));out+=char(0x80|((cp>>12)&63));out+=char(0x80|((cp>>6)&63));out+=char(0x80|(cp&63));}
}
inline std::string entities(std::string_view s){
    std::string out;out.reserve(s.size());
    for(size_t i=0;i<s.size();++i){
        if(s[i]!='&'){out+=s[i];continue;}
        auto relative=s.substr(i+1,12).find(';');
        auto end=relative==s.npos?s.npos:i+1+relative;
        if(end==s.npos||end-i>12){out+='&';continue;}
        auto name=s.substr(i+1,end-i-1);unsigned cp=0;bool ok=true;
        if(name=="amp")cp='&';else if(name=="lt")cp='<';else if(name=="gt")cp='>';else if(name=="quot")cp='"';
        else if(name=="apos"||name=="#39")cp='\'';else if(name=="nbsp")cp=' ';
        else if(!name.empty()&&name.front()=='#'){
            size_t at=1;unsigned base=10;if(at<name.size()&&(name[at]=='x'||name[at]=='X')){++at;base=16;}
            if(at==name.size())ok=false;
            for(;at<name.size()&&ok;++at){char c=name[at];unsigned v=c>='0'&&c<='9'?c-'0':c>='a'&&c<='f'?10+c-'a':c>='A'&&c<='F'?10+c-'A':99;
                if(v>=base||cp>0x10ffff/base)ok=false;else cp=cp*base+v;}
        }else ok=false;
        if(ok){scalar(out,cp);i=end;}else out+='&';
    }return out;
}
inline std::string attribute(std::string_view tag,std::string_view key){
    size_t p=0;while(p<tag.size()&&!space(tag[p]))++p;
    while(p<tag.size()){
        while(p<tag.size()&&(space(tag[p])||tag[p]=='/'))++p;
        auto start=p;while(p<tag.size()&&!space(tag[p])&&tag[p]!='='&&tag[p]!='/')++p;
        if(start==p){++p;continue;}
        auto name=lower(tag.substr(start,p-start));while(p<tag.size()&&space(tag[p]))++p;
        if(p==tag.size()||tag[p]!='=')continue;
        ++p;while(p<tag.size()&&space(tag[p]))++p;if(p==tag.size())break;
        char q=tag[p];std::string_view v;
        if(q=='"'||q=='\''){start=++p;while(p<tag.size()&&tag[p]!=q)++p;v=tag.substr(start,p-start);if(p<tag.size())++p;}
        else {start=p;while(p<tag.size()&&!space(tag[p]))++p;v=tag.substr(start,p-start);}
        if(name==key)return entities(v);
    }return {};
}
inline void append(std::string& out,std::string_view s,size_t cap){
    for(char c:s){if(out.size()>=cap)break;if(space(c)){if(!out.empty()&&!space(out.back()))out+=' ';}
        else if(static_cast<unsigned char>(c)>=32)out+=c;}
}
inline void line(std::string& out){
    while(!out.empty()&&out.back()==' ')out.pop_back();
    if(!out.empty()&&out.back()!='\n'&&out.size()<text_limit)out+='\n';
}
inline bool block(std::string_view s){
    return s=="p"||s=="div"||s=="section"||s=="article"||s=="main"||s=="br"||s=="hr"||s=="li"||s=="ul"||s=="ol"||s=="tr"||s=="table"||s=="blockquote"||s=="pre"||(s.size()==2&&s[0]=='h'&&s[1]>='1'&&s[1]<='6');
}
// A deliberately small, non-executing HTML-to-native-reader parser.
// No resource fetches, event handlers, CSS evaluation or scripting.
inline Document parse(std::string_view html){
    Document d;if(html.size()>body_limit){html=html.substr(0,body_limit);d.truncated=true;}
    const auto lc=lower(html);std::string raw;bool title=false,head=false;
    size_t active=link_limit, heading_start=0;unsigned heading_level=0;
    auto finish_heading=[&](){
        if(heading_level&&d.headings.size()<heading_limit&&heading_start<d.text.size()){
            auto end=std::min(d.text.size(),heading_start+160);
            while(end<d.text.size()&&end>heading_start&&(static_cast<unsigned char>(d.text[end])&0xc0)==0x80)--end;
            auto label=d.text.substr(heading_start,end-heading_start);
            while(!label.empty()&&space(label.back()))label.pop_back();
            if(!label.empty())d.headings.push_back({heading_level,heading_start,std::move(label)});
        }
        heading_level=0;
    };
    for(size_t i=0;i<html.size();){
        if(d.text.size()>=text_limit){d.truncated=true;break;}
        if(!raw.empty()){
            auto end=lc.find("</"+raw,i);
            if(end==lc.npos)break;
            auto boundary=end+raw.size()+2;
            if(boundary<lc.size()&&!space(lc[boundary])&&lc[boundary]!='>'){i=boundary;continue;}
            i=end;raw.clear();
        }
        if(html[i]!='<'){
            auto end=html.find('<',i);if(end==html.npos)end=html.size();
            auto v=entities(html.substr(i,end-i));
            if(title)append(d.title,v,240);
            else if(!head){append(d.text,v,text_limit);if(active<d.links.size())append(d.links[active].label,v,160);}
            i=end;continue;
        }
        if(html.substr(i,4)=="<!--"){auto end=html.find("-->",i+4);if(end==html.npos)break;i=end+3;continue;}
        size_t end=i+1;char quote=0;
        for(;end<html.size();++end){char c=html[end];if(quote){if(c==quote)quote=0;}else if(c=='"'||c=='\'')quote=c;else if(c=='>')break;}
        if(end==html.size())break;
        auto tag=html.substr(i+1,end-i-1);i=end+1;
        bool closing=!tag.empty()&&tag.front()=='/';if(closing)tag.remove_prefix(1);
        while(!tag.empty()&&space(tag.front()))tag.remove_prefix(1);
        auto n=tag.find_first_of(" \t\r\n\f/");auto name=lower(tag.substr(0,n));
        if(name=="head"){head=!closing;continue;}
        if(name=="title"){title=!closing;continue;}
        if(!closing&&(name=="script"||name=="style"||name=="template"||name=="noscript"||name=="iframe"||name=="object"||name=="svg")){raw=name;continue;}
        if(head||title)continue;
        const bool is_heading=name.size()==2&&name[0]=='h'&&name[1]>='1'&&name[1]<='6';
        if(is_heading)finish_heading();
        if(block(name))line(d.text);
        if(is_heading&&!closing){heading_level=static_cast<unsigned>(name[1]-'0');heading_start=d.text.size();}
        if(name=="li"&&!closing)append(d.text,"• ",text_limit);
        if(name=="a"){
            active=link_limit;
            if(!closing&&d.links.size()<link_limit){
                auto href=attribute(tag,"href");
                if(!href.empty()&&href.size()<=4096){active=d.links.size();d.links.push_back({std::move(href),{}});}
            }
        }
        if(!closing&&name=="img"){auto alt=attribute(tag,"alt");append(d.text,alt,text_limit);}
    }
    finish_heading();
    for(auto& link:d.links)if(link.label.empty())link.label=link.target.substr(0,160);
    if(d.title.empty())d.title="Document";
    if(d.text.empty())d.text="No readable text in this document.";
    return d;
}
}
