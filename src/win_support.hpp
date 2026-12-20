#pragma once
#include <windows.h>
#include <string>
std::wstring wide(const std::string& s) {
    if(s.empty())return {};
    int n=MultiByteToWideChar(CP_UTF8,MB_ERR_INVALID_CHARS,s.data(),static_cast<int>(s.size()),nullptr,0);
    if(n<=0)return {};
    std::wstring out(n,L'\0');
    MultiByteToWideChar(CP_UTF8,MB_ERR_INVALID_CHARS,s.data(),static_cast<int>(s.size()),out.data(),n);
    return out;
}
std::string utf8(const std::wstring& s) {
    if(s.empty())return {};
    int n=WideCharToMultiByte(CP_UTF8,WC_ERR_INVALID_CHARS,s.data(),static_cast<int>(s.size()),nullptr,0,nullptr,nullptr);
    if(n<=0)return {};
    std::string out(n,'\0');
    WideCharToMultiByte(CP_UTF8,WC_ERR_INVALID_CHARS,s.data(),static_cast<int>(s.size()),out.data(),n,nullptr,nullptr);
    return out;
}
std::wstring text(HWND w) {
    int n=GetWindowTextLengthW(w);std::wstring s(static_cast<size_t>(n)+1,L'\0');
    GetWindowTextW(w,s.data(),n+1);s.resize(n);return s;
}
std::wstring quote(const std::wstring& s) {
    std::wstring r=L"\""; size_t slashes=0;
    for(wchar_t c:s) {
        if(c==L'\\'){++slashes;continue;}
        if(c==L'"'){r.append(slashes*2+1,L'\\');r+=c;}
        else {r.append(slashes,L'\\');r+=c;}
        slashes=0;
    } r.append(slashes*2,L'\\');r+=L'"';return r;
}
struct Handle {
    HANDLE value=nullptr;
    Handle()=default;explicit Handle(HANDLE h):value(h){}
    Handle(const Handle&)=delete; Handle& operator=(const Handle&)=delete;
    ~Handle(){reset();}
    void reset(HANDLE h=nullptr){if(value&&value!=INVALID_HANDLE_VALUE)CloseHandle(value);value=h;}
    explicit operator bool()const{return value&&value!=INVALID_HANDLE_VALUE;}
};
