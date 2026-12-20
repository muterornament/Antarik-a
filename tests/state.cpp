#include "state.hpp"
#include <cassert>
#include <chrono>
int main(){
    namespace a=antariksa;namespace fs=std::filesystem;
    a::State state;
    assert(!state.remember_history&&!state.restore_session&&state.memory=="ultra");
    auto p=fs::temp_directory_path()/("antariksa-state-"+std::to_string(std::chrono::steady_clock::now().time_since_epoch().count()));
    assert(a::toggle_bookmark(state,{"https://example.org/?x=%20","Title\t_test & unicode \xE0\xAE\xA4"}));
    assert(!a::toggle_bookmark(state,{"https://example.org/?x=%20","Title"}));
    assert(a::toggle_bookmark(state,{"https://example.org/?x=%20","Title\t_test"}));
    assert(!a::add_record(state.history,{"http://127.0.0.1:5123/search?q=private","Private"},200));
    assert(!a::add_record(state.history,{"https://user:pw@example.org/","Credentials"},200));
    assert(!a::add_record(state.history,{"file:///C:/private.txt","Private"},200));
    for(int i=0;i<250;++i)assert(a::add_record(state.history,{"https://example.org/"+std::to_string(i),"title"},a::MAX_HISTORY));
    assert(state.history.size()==200&&state.history.front().url=="https://example.org/249");
    state.session.push_back({"https://example.org/restore","Restore"});
    assert(a::save_state(p,state));
    auto loaded=a::load_state(p);
    assert(loaded.history.empty()&&loaded.session.empty()&&loaded.bookmarks.size()==1);
    state.remember_history=true;state.restore_session=true;state.memory="low";state.crawl_pages=50;
    assert(a::save_state(p,state));
    loaded=a::load_state(p);
    assert(loaded.history.size()==200&&loaded.session.size()==1&&loaded.memory=="low"&&loaded.crawl_pages==50);
    assert(loaded.bookmarks[0].url=="https://example.org/?x=%20");
    assert(loaded.bookmarks[0].title=="Title _test");
    state.remember_history=false;
    assert(a::save_state(p,state));assert(a::load_state(p).history.empty());
    {std::ofstream bad(p,std::ios::binary|std::ios::trunc);bad<<"bad format";}
    assert(a::load_state(p).bookmarks.empty());
    fs::remove(p);
}
