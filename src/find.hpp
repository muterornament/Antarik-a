#pragma once
#include <array>
#include <string_view>
#include <algorithm>
namespace antariksa {
// Bounded KMP literal search: ASCII case folding; non-ASCII matches exactly.
// A 256-entry stack prefix table prevents adversarial repeated-text quadratic scans.
inline wchar_t fold(wchar_t c){return c>=L'A'&&c<=L'Z'?c+(L'a'-L'A'):c;}
inline size_t find_wrap(std::wstring_view text,std::wstring_view needle,size_t start,bool backward){
    if(needle.empty()||needle.size()>256||needle.size()>text.size())return text.npos;
    std::array<size_t,256> prefix{};
    for(size_t i=1,j=0;i<needle.size();++i){
        while(j&&fold(needle[i])!=fold(needle[j]))j=prefix[j-1];
        if(fold(needle[i])==fold(needle[j]))++j;
        prefix[i]=j;
    }
    start=std::min(start,text.size());
    size_t first=text.npos,last=text.npos,prior=text.npos;
    for(size_t i=0,j=0;i<text.size();++i){
        while(j&&fold(text[i])!=fold(needle[j]))j=prefix[j-1];
        if(fold(text[i])==fold(needle[j]))++j;
        if(j==needle.size()){
            const size_t at=i+1-j;
            if(!backward&&at>=start)return at;
            if(first==text.npos)first=at;
            last=at;
            if(at<start)prior=at;
            j=prefix[j-1];
        }
    }
    return backward?(prior==text.npos?last:prior):first;
}
}
