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
    assert(address("localhost:8080/path",root)=="http://localhost:8080/path");
    assert(address("example.org:8443/x",root)=="https://example.org:8443/x");
    assert(address("? example.org",root)==root+"/search?q=example.org");
    assert(address("? file:///secret",root)==root+"/search?q=file%3A%2F%2F%2Fsecret");
    assert(address("https://user:password@example.org/",root).empty());
    assert(address("https://example.org\\bad",root).empty());
    assert(antariksa::local_endpoint("Search listening at http://127.0.0.1:5123\r\n")=="http://127.0.0.1:5123");
    assert(antariksa::local_endpoint("http://127.0.0.1:5123").empty());
    assert(antariksa::local_endpoint("http://127.0.0.1:65536\n").empty());
    assert(antariksa::percent("\xE0\xAE\xA4")=="%E0%AE%A4");
}
