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
inline std::string address(std::string value,std::string_view root){
    value=trim(std::move(value));
    if(value.empty()) return std::string(root);
    if(http(value)) return value;
    // Do not dispatch other URI schemes or shell commands.
    if(value.find("://")!=std::string::npos) return {};
    if(value.find_first_of(" \t\r\n")==std::string::npos) {
        auto host=value.substr(0,value.find('/'));
        if((host.find('.')!=std::string::npos||starts(host,"localhost:")||host=="localhost")
            &&host.find_first_of("@\\?#:")==std::string::npos)
            return "https://"+value;
        if(starts(host,"localhost:")||host=="localhost") return "http://"+value;
    }
    if(root.empty())return {};
    return std::string(root)+"/search?q="+percent(value);
}
}
