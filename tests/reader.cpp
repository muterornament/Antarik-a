#include "reader.hpp"
#include "devtools.hpp"
#include "find.hpp"
#include <cassert>
int main(){
    using namespace antariksa::reader;
    auto d=parse("<html><head><title>Hi &amp; there</title><style>hidden</style></head><body><h1>Hello</h1><p>world &lt;3 &#x1f600;</p><!-- secret --><script>bad()</script><a href='/p?a=1&amp;b=2'>Read <b>more</b></a><img alt='Picture'></body></html>");
    assert(d.title=="Hi & there");
    assert(d.headings.size()==1&&d.headings[0].level==1&&d.headings[0].offset==0&&d.headings[0].label=="Hello");
    auto sections=parse("<p>Intro</p><h2>First <b>section</b></h2><script><h1>hidden</h1></script><h3>Second</h3>");
    assert(sections.headings.size()==2&&sections.headings[0].label=="First section");
    assert(sections.text.substr(sections.headings[1].offset,6)=="Second");
    std::string repeated;for(int i=0;i<100;++i)repeated+="<h1>Heading</h1>";
    assert(parse(repeated).headings.size()==heading_limit);
    using antariksa::find_wrap;
    assert(find_wrap(L"One two ONE",L"one",0,false)==0);
    assert(find_wrap(L"One two ONE",L"one",1,false)==8);
    assert(find_wrap(L"One two ONE",L"one",11,false)==0);
    assert(find_wrap(L"One two ONE",L"one",8,true)==0);
    assert(find_wrap(L"One two ONE",L"one",0,true)==8);
    assert(find_wrap(L"One two ONE",L"missing",0,false)==std::wstring::npos);
    assert(find_wrap(L"aaaaa",L"aaa",2,false)==2);
    assert(find_wrap(L"aaaaa",L"aaa",2,true)==1);
    assert(find_wrap(std::wstring(100000,L'a'),std::wstring(255,L'a')+L'b',0,false)==std::wstring::npos);
    assert(d.text.find("Hello\nworld <3")!=std::string::npos);
    assert(d.text.find("bad()")==std::string::npos&&d.text.find("secret")==std::string::npos);
    assert(d.links.size()==1&&d.links[0].target=="/p?a=1&b=2"&&d.links[0].label=="Read more");
    assert(d.text.find("Picture")!=std::string::npos);
    assert(parse("<script>bad</scriptfoo>still bad</script><p>good</p>").text=="good\n");
    assert(parse("<iframe>bad</iframe><p>ok</p>").text=="ok\n");
    assert(parse("<a checked href=\"https://example.org/a>b\">link</a>").links[0].target=="https://example.org/a>b");
    assert(parse(std::string(body_limit+1,'x')).truncated);
    auto bounded=parse(std::string(text_limit+100,'x'));assert(bounded.text.size()<=text_limit);
    assert(entities("&#0; &#xD800; &amp;")=="\xef\xbf\xbd \xef\xbf\xbd &");
    assert(antariksa::json_string(L"a\"\\\n")==L"\"a\\\"\\\\\\u000a\"");
    std::wstring log;for(int i=0;i<200;++i)antariksa::append_console(log,std::wstring(4000,L'x'));
    assert(log.size()<=antariksa::console_limit);
}
