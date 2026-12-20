#pragma once
#include <string>
#include <algorithm>
#include <string_view>

namespace antariksa {
// CDP receives JSON, never interpolate an unescaped JavaScript expression.
inline std::wstring json_string(std::wstring_view s) {
    constexpr wchar_t hex[]=L"0123456789abcdef";
    std::wstring out=L"\"";
    for(wchar_t c:s) {
        if(c==L'"'||c==L'\\'){out+=L'\\';out+=c;}
        else if(c<32){out+=L"\\u00";out+=hex[(c>>4)&15];out+=hex[c&15];}
        else out+=c;
    }
    out+=L'"';return out;
}
inline std::wstring evaluate_params(std::wstring_view expression) {
    return L"{\"expression\":"+json_string(expression)+L",\"returnByValue\":true,\"awaitPromise\":false,\"userGesture\":false}";
}
constexpr size_t console_limit=32768;
inline void append_console(std::wstring& log,std::wstring_view line) {
    const auto size=std::min(line.size(),size_t(4096));
    log.append(line.substr(0,size));
    if(size<line.size())log+=L" … [truncated]";
    log+=L"\r\n";
    if(log.size()>console_limit)log.erase(0,log.size()-console_limit);
}
}
