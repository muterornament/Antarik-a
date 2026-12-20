#include "navigation.hpp"
#include <cassert>
int main(){
    using antariksa::address;
    const std::string root="http://127.0.0.1:1234";
    assert(address(" rust memory ",root)==root+"/search?q=rust%20memory");
    assert(address("C++ & HTML",root)==root+"/search?q=C%2B%2B%20%26%20HTML");
    assert(address("https://example.org/a",root)=="https://example.org/a");
    assert(address("example.org/a",root)=="https://example.org/a");
    assert(address("file:///C:/secret",root).empty());
    assert(address("javascript:alert(1)",root)==root+"/search?q=javascript%3Aalert%281%29");
    assert(address("search",{}).empty());
    assert(antariksa::percent("\xE0\xAE\xA4")=="%E0%AE%A4");
}
