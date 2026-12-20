#pragma once
#include <string>
#include <string_view>
#include <algorithm>
#include <cctype>

namespace antariksa {
inline std::string trim(std::string value) {
    auto space=[](unsigned char c){return std::isspace(c)!=0;};
    auto a=std::find_if_not(value.begin(),value.end(),space);
    auto b=std::find_if_not(value.rbegin(),value.rend(),space).base();
    return a<b?std::string(a,b):std::string();
}
inline std::string percent(std::string_view value) {
    constexpr char hex[]="0123456789ABCDEF";
    std::string out;
    for(unsigned char c:value) {
        if((c>='a'&&c<='z')||(c>='A'&&c<='Z')||(c>='0'&&c<='9')||c=='-'||c=='_'||c=='.'||c=='~') out+=char(c);
        else {out+='%';out+=hex[c>>4];out+=hex[c&15];}
    }
    return out;
}
inline bool starts(std::string_view v,std::string_view prefix) {
    return v.size()>=prefix.size()&&std::equal(prefix.begin(),prefix.end(),v.begin(),
        [](unsigned char a,unsigned char b){return std::tolower(a)==std::tolower(b);});
}
inline bool http(std::string_view v){return starts(v,"http://")||starts(v,"https://");}
inline bool safe_text(std::string_view v) {
    return !v.empty() && std::none_of(v.begin(),v.end(),[](unsigned char c){return c<=32||c==127||c=='\\';});
}
inline std::string_view authority(std::string_view url) {
    if(!http(url))return {};
    auto i=url.find("://")+3;
    return url.substr(i,url.find_first_of("/?#",i)-i);
}
inline bool valid_port(std::string_view port){
    if(port.empty()||port.size()>5)return false;
    unsigned n=0;
    for(char c:port){if(c<'0'||c>'9')return false;n=10*n+unsigned(c-'0');}
    return n>0&&n<=65535;
}
inline bool safe_http(std::string_view url){
    auto host=authority(url);
    return http(url)&&url.size()<=4096&&safe_text(url)&&!host.empty()&&host.find('@')==std::string_view::npos;
}
inline bool loopback(std::string_view url){
    auto a=authority(url);
    return starts(a,"localhost:")||(a.size()==9&&starts(a,"localhost"))||starts(a,"127.")||starts(a,"[::1]")||starts(a,"0.0.0.0");
}
inline bool persistable(std::string_view url){
    return url.size()<=2048&&safe_http(url)&&!loopback(url);
}
inline bool bare_host(std::string_view host) {
    if(host.empty()||host.size()>253||host.front()=='.'||host.back()=='.')return false;
    bool dot=false; size_t begin=0;
    for(size_t i=0;i<=host.size();++i){
        if(i==host.size()||host[i]=='.'){
            if(i==begin||i-begin>63||host[begin]=='-'||host[i-1]=='-')return false;
            dot|=i<host.size();begin=i+1;
        }else if(!((host[i]>='a'&&host[i]<='z')||(host[i]>='A'&&host[i]<='Z')||
                   (host[i]>='0'&&host[i]<='9')||host[i]=='-'))return false;
    }
    return dot||(starts(host,"localhost")&&host.size()==9);
}
inline std::string search_url(std::string_view value,std::string_view root){
    return root.empty()||value.empty()?std::string():std::string(root)+"/search?q="+percent(value);
}
inline std::string address(std::string value,std::string_view root){
    value=trim(std::move(value));
    if(value.empty()) return std::string(root);
    if(value.front()=='?')return search_url(trim(value.substr(1)),root);
    if(http(value)) return safe_http(value)?value:std::string();
    if(value.find("://")!=std::string::npos)return {};
    if(safe_text(value)){
        auto host=std::string_view(value).substr(0,value.find_first_of("/?#"));
        auto colon=host.find(':');
        auto name=host.substr(0,colon);
        if(bare_host(name)&&(colon==std::string_view::npos||valid_port(host.substr(colon+1)))){
            bool local=(name.size()==9&&starts(name,"localhost"))||starts(name,"127.");
            return std::string(local?"http://":"https://")+value;
        }
    }
    return search_url(value,root);
}
// Parse only the bundled engine's complete loopback startup announcement.
inline std::string local_endpoint(std::string_view output){
    // The prefix is UTF-8; match the ASCII URL at the end of the engine line.
    constexpr std::string_view prefix="http://127.0.0.1:";
    auto at=output.find(prefix);if(at==std::string_view::npos)return {};
    auto p=at+prefix.size(),end=p;
    while(end<output.size()&&output[end]>='0'&&output[end]<='9')++end;
    if(end==output.size()||!valid_port(output.substr(p,end-p))||(output[end]!='\r'&&output[end]!='\n'))return {};
    return std::string(prefix)+std::string(output.substr(p,end-p));
}
}
