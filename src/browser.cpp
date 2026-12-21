#include <windows.h>
#include <commctrl.h>
#include <commdlg.h>
#include <shlobj.h>
#include <shellapi.h>
#include <shlwapi.h>
#include <psapi.h>
#include <wrl.h>
#include <WebView2.h>
#include <filesystem>
#include <memory>
#include <vector>
#include <string>
#include <algorithm>
#include <stdexcept>
#include "navigation.hpp"
#include "state.hpp"
#include "win_support.hpp"
#include "devtools.hpp"
#include "chrome.hpp"

using Microsoft::WRL::Callback;
using Microsoft::WRL::ComPtr;
namespace fs=std::filesystem;
enum : UINT { ID_BACK=101,ID_FORWARD,ID_RELOAD,ID_HOME,ID_GO,ID_NEW,ID_CLOSE,ID_DEV,ID_INDEX,ID_OPEN,
              ID_ADDRESS,ID_TABS,ID_STATUS,ID_FOCUS,ID_STOP,
              ID_BOOKMARK,ID_BOOKMARK_CLEAR,ID_HISTORY_TOGGLE,ID_HISTORY_CLEAR,ID_RESTORE_TOGGLE,ID_REOPEN,
              ID_UNLOAD,ID_ZOOM_IN,ID_ZOOM_OUT,ID_ZOOM_RESET,ID_DOWNLOADS,ID_CLEAR_DATA,
              ID_PROFILE_ULTRA,ID_PROFILE_LOW,ID_PROFILE_BALANCED,ID_CRAWL_12,ID_CRAWL_50,ID_CRAWL_100,
              ID_SEARCH_RESTART,ID_SEARCH_STATUS,ID_CRAWL_CANCEL,ID_ABOUT,ID_CONSOLE,ID_EXECUTE,ID_CONSOLE_CLEAR,ID_DOM,ID_SOURCE,ID_CONSOLE_HIDE,ID_LITE,ID_NETWORK,ID_FIND_OPEN,ID_FIND_NEXT,ID_FIND_PREV,ID_FIND_CLOSE,ID_RESOURCE_INFO,ID_DASHBOARD,ID_PLACES,ID_SHOPPING,ID_IMPORT_PAGES,ID_IMPORT_LISTINGS,ID_TIMER=201,
              ID_BOOKMARK_BASE=1000,ID_HISTORY_BASE=1200,ID_RECENT_BASE=1500 };
constexpr size_t MAX_TABS=12;
struct Tab {
    ComPtr<ICoreWebView2Controller> controller;
    ComPtr<ICoreWebView2> view;
    std::wstring title=L"New tab",pending=L"about:blank",location;
    bool closed=false,allow_file=false,attaching=false,loading=false,capture=false,console_subscribed=false;
    unsigned long long generation=0;
    std::wstring console;
    ComPtr<ICoreWebView2DevToolsProtocolEventReceiver> console_events;
    ~Tab(){if(controller)controller->Close();}
};
struct App {
    HWND window=nullptr,edit=nullptr,tabs_control=nullptr,status=nullptr;
    HWND console_title=nullptr,console_log=nullptr,console_input=nullptr,find_input=nullptr;
    HFONT ui_font=nullptr,mono_font=nullptr;
    bool console_visible=false,console_dirty=false,find_open=false,importing=false;
    HINSTANCE instance=nullptr;
    std::vector<std::pair<UINT,HWND>> buttons;
    std::vector<std::shared_ptr<Tab>> tabs;
    size_t active=0;
    ComPtr<ICoreWebView2Environment> environment;
    fs::path dir,data,db,state_path;
    Handle job,search_process,crawl_process,search_pipe,crawl_pipe;
    std::string root,boot_output,crawl_output;
    antariksa::State state;
    std::vector<antariksa::PageRecord> recent,bookmark_menu_rows,history_menu_rows,recent_menu_rows;
    HMENU menu=nullptr,bookmarks_menu=nullptr,history_menu=nullptr,privacy_menu=nullptr,search_menu=nullptr,tab_menu=nullptr;
    bool closed=false,search_failed=false,dirty=false,clearing_data=false;
    ULONGLONG started_at=0,last_save=0;
    std::shared_ptr<Tab> current(){return active<tabs.size()?tabs[active]:nullptr;}
    void message(const std::wstring& s){if(status)SetWindowTextW(status,s.c_str());}
    HWND button(UINT id,const wchar_t* name) {
        HWND h=CreateWindowExW(0,L"BUTTON",name,WS_CHILD|WS_VISIBLE|WS_TABSTOP|BS_OWNERDRAW,
            0,0,0,0,window,reinterpret_cast<HMENU>(static_cast<UINT_PTR>(id)),instance,nullptr);
        buttons.push_back({id,h});return h;
    }
    HWND find(UINT id){for(auto [i,w]:buttons)if(i==id)return w;return nullptr;}
    void font(HWND h){SendMessageW(h,WM_SETFONT,reinterpret_cast<WPARAM>(ui_font?ui_font:GetStockObject(DEFAULT_GUI_FONT)),TRUE);}
    HWND panel_control(const wchar_t* cls,const wchar_t* name,DWORD style,DWORD ex=0){
        auto h=CreateWindowExW(ex,cls,name,WS_CHILD|style,0,0,0,0,window,nullptr,instance,nullptr);
        font(h);return h;
    }
    bool panel_button(UINT id){return id==ID_EXECUTE||id==ID_CONSOLE_CLEAR||id==ID_DOM||id==ID_SOURCE||id==ID_CONSOLE_HIDE||id==ID_NETWORK;}
    void refresh_console(){
        auto t=current();if(!console_visible||!console_log)return;console_dirty=false;
        auto title=L"Developer console  ·  "+(t?t->title:std::wstring(L"No tab"));
        SetWindowTextW(console_title,title.substr(0,150).c_str());
        SetWindowTextW(console_log,t?t->console.c_str():L"");
        SendMessageW(console_log,EM_SETSEL,static_cast<WPARAM>(-1),static_cast<LPARAM>(-1));SendMessageW(console_log,EM_SCROLLCARET,0,0);
    }
    void log(const std::shared_ptr<Tab>& t,const std::wstring& line){
        if(!t||t->closed)return;antariksa::append_console(t->console,line);if(t==current())console_dirty=true;
    }
    void capture_console(const std::shared_ptr<Tab>& t,bool enable){
        if(!t||!t->view||t->capture==enable)return;
        if(enable&&!t->console_subscribed){
            if(FAILED(t->view->GetDevToolsProtocolEventReceiver(L"Runtime.consoleAPICalled",&t->console_events))||!t->console_events)return;
            EventRegistrationToken token{};
            if(FAILED(t->console_events->add_DevToolsProtocolEventReceived(Callback<ICoreWebView2DevToolsProtocolEventReceivedEventHandler>(
                [this,weak=std::weak_ptr<Tab>(t)](ICoreWebView2* sender,ICoreWebView2DevToolsProtocolEventReceivedEventArgs* args)->HRESULT{
                    auto tab=weak.lock();if(closed||!tab||tab->closed||!tab->capture||sender!=tab->view.Get())return S_OK;
                    LPWSTR json=nullptr;if(SUCCEEDED(args->get_ParameterObjectAsJson(&json))&&json){log(tab,L"console: "+std::wstring(json,std::min<size_t>(wcslen(json),4096)));CoTaskMemFree(json);}return S_OK;
                }).Get(),&token)))return;
            t->console_subscribed=true;
        }
        t->capture=enable;
        if(FAILED(t->view->CallDevToolsProtocolMethod(enable?L"Runtime.enable":L"Runtime.disable",L"{}",
            Callback<ICoreWebView2CallDevToolsProtocolMethodCompletedHandler>([](HRESULT,LPCWSTR)->HRESULT{return S_OK;}).Get())))t->capture=false;
    }
    void toggle_console(bool visible){
        console_visible=visible;auto t=current();capture_console(t,visible);layout();refresh_console();
        if(visible)SetFocus(console_input);else if(t&&t->controller)t->controller->MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC);
    }
    void evaluate(const std::wstring& expression){
        auto t=current();if(!t||!t->view||t->loading){message(L"Wait for the active page to finish loading.");return;}
        if(expression.empty()||expression.size()>4096)return;
        log(t,L"> "+expression);
        const auto generation=t->generation;auto view=t->view.Get();auto params=antariksa::evaluate_params(expression);
        HRESULT hr=t->view->CallDevToolsProtocolMethod(L"Runtime.evaluate",params.c_str(),
            Callback<ICoreWebView2CallDevToolsProtocolMethodCompletedHandler>(
                [this,weak=std::weak_ptr<Tab>(t),generation,view](HRESULT result,LPCWSTR json)->HRESULT{
                    auto tab=weak.lock();if(closed||!tab||tab->closed||tab->view.Get()!=view||tab->generation!=generation)return S_OK;
                    log(tab,FAILED(result)?L"Evaluation failed.":json?L"← "+std::wstring(json,std::min<size_t>(wcslen(json),4096)):L"No result");return S_OK;
                }).Get());
        if(FAILED(hr))log(t,L"Could not dispatch evaluation.");
    }
    void toggle_find(bool visible){
        find_open=visible;layout();
        if(visible){SetFocus(find_input);SendMessageW(find_input,EM_SETSEL,0,-1);}
        else if(auto t=current();t&&t->controller)t->controller->MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC);
    }
    void find_text(bool backward){
        if(!find_open){toggle_find(true);return;}
        auto t=current();auto needle=text(find_input);
        if(!t||!t->view||t->loading||needle.empty()||needle.size()>256)return;
        auto script=L"typeof window.find==='function' && window.find("+antariksa::json_string(needle)+L",false,"+(backward?L"true":L"false")+L",true,false,true,false)";
        auto gen=t->generation;
        auto hr=t->view->ExecuteScript(script.c_str(),Callback<ICoreWebView2ExecuteScriptCompletedHandler>(
            [this,weak=std::weak_ptr<Tab>(t),gen](HRESULT result,LPCWSTR json)->HRESULT{
                auto tab=weak.lock();if(closed||!tab||tab->closed||tab!=current()||tab->generation!=gen||!find_open)return S_OK;
                message(SUCCEEDED(result)&&json&&std::wstring_view(json)==L"true"?L"Match found (wrap enabled).":L"No match or find unavailable on this page.");return S_OK;
            }).Get());
        if(FAILED(hr))message(L"Find unavailable.");
    }
    void resource_info(){
        auto describe=[](HANDLE process)->std::wstring{
            PROCESS_MEMORY_COUNTERS_EX counters{};counters.cb=sizeof(counters);
            if(!process||!GetProcessMemoryInfo(process,reinterpret_cast<PROCESS_MEMORY_COUNTERS*>(&counters),sizeof(counters)))return L"unavailable";
            return std::to_wstring(counters.WorkingSetSize/1024)+L" KiB working set; "+std::to_wstring(counters.PrivateUsage/1024)+L" KiB private commit";
        };
        auto info=L"Browser host: "+describe(GetCurrentProcess())+L"\nLocal Akṣaya: "+describe(search_process.value)+L"\nIndexing worker: "+describe(crawl_process.value)+L"\nTabs: "+std::to_wstring(tabs.size())+L"\nSearch profile: "+wide(state.memory)+L"\n\nWebView2 renderer/GPU/network child processes are not included. These are snapshots, not total browser RAM.";
        MessageBoxW(window,info.c_str(),L"Resource information",MB_OK|MB_ICONINFORMATION);
    }
    void search_view(const char* path){
        if(root.empty())message(L"Start Akṣaya first.");else navigate(current(),wide(root+path));
    }
    void import_feed(bool listings){
        if(crawl_process){message(L"An indexing task is already running.");return;}
        if(root.empty()){message(L"Start Akṣaya first.");return;}
        wchar_t path[32768]={};OPENFILENAMEW f{};f.lStructSize=sizeof(f);f.hwndOwner=window;f.lpstrFile=path;f.nMaxFile=32768;
        f.lpstrFilter=L"JSON Lines feeds\0*.jsonl\0All files\0*.*\0";f.Flags=OFN_FILEMUSTEXIST|OFN_NOCHANGEDIR;
        if(!GetOpenFileNameW(&f))return;
        if(MessageBoxW(window,L"Import this trusted local data feed into the Akṣaya index? Imported sources and content are operator-provided, not verified.",L"Import JSONL",MB_OKCANCEL|MB_ICONQUESTION)!=IDOK)return;
        crawl_output.clear();crawl_pipe.reset();
        if(!launch({L"--db",db.wstring(),L"--memory",wide(state.memory),listings?L"import-listings":L"import-pages",path},crawl_process,&crawl_pipe,true)){
            message(L"Could not launch import worker.");return;
        }
        importing=true;message(L"Importing feed in the background.");
    }
    void layout(){
        if(!edit)return;RECT r{};GetClientRect(window,&r);int w=r.right,h=r.bottom,x=10;
        MoveWindow(tabs_control,10,7,std::max(0,w-154),33,TRUE);
        TabCtrl_SetItemSize(tabs_control,std::clamp((w-166)/static_cast<int>(std::max<size_t>(1,tabs.size())),100,212),29);
        MoveWindow(find(ID_NEW),w-138,7,62,32,TRUE);MoveWindow(find(ID_CLOSE),w-72,7,62,32,TRUE);
        for(UINT id:{ID_BACK,ID_FORWARD,ID_RELOAD,ID_HOME}){MoveWindow(find(id),x,48,62,32,TRUE);x+=66;}
        int aw=std::max(100,w-x-338);MoveWindow(edit,x,48,aw,32,TRUE);x+=aw+5;
        for(UINT id:{ID_GO,ID_BOOKMARK,ID_CONSOLE,ID_INDEX,ID_OPEN}){MoveWindow(find(id),x,48,62,32,TRUE);x+=65;}
        MoveWindow(status,10,std::max(88,h-25),std::max(0,w-20),22,TRUE);
        int content_top=find_open?123:87;
        if(find_input){ShowWindow(find_input,find_open?SW_SHOW:SW_HIDE);MoveWindow(find_input,10,86,std::max(100,w-288),30,TRUE);}
        int fx=w-270;
        for(UINT id:{ID_FIND_PREV,ID_FIND_NEXT,ID_FIND_CLOSE}){auto b=find(id);if(b){ShowWindow(b,find_open?SW_SHOW:SW_HIDE);MoveWindow(b,fx,86,84,30,TRUE);fx+=87;}}
        int bottom=std::max(content_top+40,h-29),panel=console_visible?std::min(265,std::max(120,(bottom-content_top)/2)):0;
        int top=bottom-panel;
        if(console_visible){
            MoveWindow(console_title,10,top+3,std::max(0,w-446),27,TRUE);
            int bx=w-432;for(UINT id:{ID_DOM,ID_SOURCE,ID_NETWORK,ID_CONSOLE_CLEAR,ID_CONSOLE_HIDE}){MoveWindow(find(id),bx,top+2,82,28,TRUE);bx+=85;}
            MoveWindow(console_log,10,top+34,std::max(0,w-20),std::max(20,panel-72),TRUE);
            MoveWindow(console_input,10,bottom-32,std::max(0,w-104),28,TRUE);
            MoveWindow(find(ID_EXECUTE),w-89,bottom-32,79,28,TRUE);
        }
        for(HWND control:{console_title,console_log,console_input})if(control)ShowWindow(control,console_visible?SW_SHOW:SW_HIDE);
        for(auto [id,control]:buttons)if(panel_button(id))ShowWindow(control,console_visible?SW_SHOW:SW_HIDE);
        RECT bounds{0,content_top,w,top};
        for(size_t i=0;i<tabs.size();++i)if(tabs[i]->controller){
            tabs[i]->controller->put_Bounds(bounds);
            tabs[i]->controller->put_IsVisible(i==active?TRUE:FALSE);
        }
    }
    void refresh() {
        auto t=current(); if(!t)return;
        if(GetFocus()!=edit)SetWindowTextW(edit,(t->location.empty()?t->pending:t->location).c_str());
        SetWindowTextW(window,(t->title+L" — Antarikṣa").c_str());
        refresh_console();
        BOOL back=FALSE,forward=FALSE;
        if(t->view){t->view->get_CanGoBack(&back); t->view->get_CanGoForward(&forward);}
        EnableWindow(find(ID_BACK),back);EnableWindow(find(ID_FORWARD),forward);
    }
    void label(const std::shared_ptr<Tab>& t) {
        auto i=std::find(tabs.begin(),tabs.end(),t);if(i==tabs.end())return;
        auto title=t->title.substr(0,32);TCITEMW item{};item.mask=TCIF_TEXT;item.pszText=title.data();
        TabCtrl_SetItem(tabs_control,static_cast<int>(i-tabs.begin()),&item);
        if(t==current())refresh();
    }
    void select(size_t i){
        if(i>=tabs.size())return;auto previous=current();if(previous!=tabs[i]){capture_console(previous,false);if(console_input)SetWindowTextW(console_input,L"");}active=i;TabCtrl_SetCurSel(tabs_control,static_cast<int>(i));layout();SetWindowTextW(edit,(tabs[i]->location.empty()?tabs[i]->pending:tabs[i]->location).c_str());refresh();attach(tabs[i]);capture_console(tabs[i],console_visible);
    }
    std::wstring home()const{return root.empty()?L"about:blank":wide(root+"/");}
    void navigate(std::shared_ptr<Tab> t,const std::wstring& target){
        if(!t||target.empty())return;t->pending=target;t->loading=t->view!=nullptr;++t->generation;
        t->allow_file=antariksa::starts(utf8(target),"file:///");
        if(t->view){if(FAILED(t->view->Navigate(target.c_str()))){t->loading=false;message(L"Navigation failed.");}}
    }
    void go(){
        auto value=utf8(text(edit));if(value.size()>4096){message(L"Address too long.");return;}
        auto target=antariksa::address(value,root);
        if(target.empty()){message(L"Akṣaya is not ready, or the URL scheme is unsupported.");return;}
        navigate(current(),wide(target));
        auto t=current();if(t&&t->controller)t->controller->MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC);
    }
    void save_now(){
        if(state.restore_session){
            state.session.clear();
            for(const auto& t:tabs){
                auto url=utf8(t->location.empty()?t->pending:t->location);
                if(antariksa::persistable(url)&&state.session.size()<antariksa::MAX_SESSION)
                    state.session.push_back({url,antariksa::title_text(utf8(t->title))});
            }
        }else state.session.clear();
        if(!antariksa::save_state(state_path,state))message(L"Browser state could not be saved.");
        else dirty=false;
        last_save=GetTickCount64();
    }
    void changed(){dirty=true;}
    antariksa::PageRecord page_record(){
        auto t=current();if(!t)return {};
        return {utf8(t->location.empty()?t->pending:t->location),utf8(t->title)};
    }
    void record_history(const std::shared_ptr<Tab>& t){
        auto url=utf8(t->location);
        if(state.remember_history&&antariksa::add_record(state.history,{url,utf8(t->title)},antariksa::MAX_HISTORY))changed();
        if(state.restore_session)changed();
    }
    static std::wstring menu_label(const antariksa::PageRecord& r){
        auto label=wide(r.title.empty()?r.url:r.title);
        if(label.empty())label=wide(r.url);
        if(label.size()>76)label=label.substr(0,73)+L"...";
        std::wstring out;for(auto c:label){if(c=='&')out+=L'&';out+=(c<32?L' ':c);}
        return out;
    }
    static void add_menu(HMENU m,UINT id,const wchar_t* name){AppendMenuW(m,MF_STRING,id,name);}
    static void separator(HMENU m){AppendMenuW(m,MF_SEPARATOR,0,nullptr);}
    static void reset_menu(HMENU m){
        while(GetMenuItemCount(m)>0)DeleteMenu(m,0,MF_BYPOSITION);
    }
    void build_menus(){
        menu=CreateMenu();tab_menu=CreatePopupMenu();bookmarks_menu=CreatePopupMenu();history_menu=CreatePopupMenu();
        auto view=CreatePopupMenu();search_menu=CreatePopupMenu();privacy_menu=CreatePopupMenu();
        AppendMenuW(menu,MF_POPUP,reinterpret_cast<UINT_PTR>(tab_menu),L"&Tabs");
        AppendMenuW(menu,MF_POPUP,reinterpret_cast<UINT_PTR>(bookmarks_menu),L"&Bookmarks");
        AppendMenuW(menu,MF_POPUP,reinterpret_cast<UINT_PTR>(history_menu),L"&History");
        AppendMenuW(menu,MF_POPUP,reinterpret_cast<UINT_PTR>(view),L"&View");
        AppendMenuW(menu,MF_POPUP,reinterpret_cast<UINT_PTR>(search_menu),L"&Akṣaya");
        AppendMenuW(menu,MF_POPUP,reinterpret_cast<UINT_PTR>(privacy_menu),L"&Privacy");
        add_menu(view,ID_ZOOM_IN,L"Zoom in	Ctrl++");add_menu(view,ID_ZOOM_OUT,L"Zoom out	Ctrl+-");
        add_menu(view,ID_ZOOM_RESET,L"Reset zoom	Ctrl+0");separator(view);
        add_menu(view,ID_FIND_OPEN,L"Find in page\tCtrl+F");add_menu(view,ID_RESOURCE_INFO,L"Resource information");add_menu(view,ID_DEV,L"Developer tools	F12");add_menu(view,ID_DOWNLOADS,L"Downloads	Ctrl+J");
        add_menu(view,ID_OPEN,L"Open local file	Ctrl+O");add_menu(view,ID_ABOUT,L"About Antarikṣa");
        add_menu(search_menu,ID_SEARCH_STATUS,L"Search engine status");add_menu(search_menu,ID_SEARCH_RESTART,L"Restart local search");
        separator(search_menu);add_menu(search_menu,ID_PROFILE_ULTRA,L"Ultra memory profile");
        add_menu(search_menu,ID_PROFILE_LOW,L"Low memory profile");add_menu(search_menu,ID_PROFILE_BALANCED,L"Balanced memory profile");
        separator(search_menu);add_menu(search_menu,ID_DASHBOARD,L"Index dashboard");add_menu(search_menu,ID_PLACES,L"Places search");add_menu(search_menu,ID_SHOPPING,L"Shopping search");
        add_menu(search_menu,ID_IMPORT_PAGES,L"Import document JSONL...");add_menu(search_menu,ID_IMPORT_LISTINGS,L"Import listing JSONL...");
        separator(search_menu);add_menu(search_menu,ID_INDEX,L"Index current website");
        add_menu(search_menu,ID_CRAWL_12,L"Crawl budget: 12 pages");add_menu(search_menu,ID_CRAWL_50,L"Crawl budget: 50 pages");
        add_menu(search_menu,ID_CRAWL_100,L"Crawl budget: 100 pages");add_menu(search_menu,ID_CRAWL_CANCEL,L"Cancel active indexing task");
        add_menu(privacy_menu,ID_HISTORY_TOGGLE,L"Save local history (opt-in)");
        add_menu(privacy_menu,ID_RESTORE_TOGGLE,L"Restore tabs at startup (opt-in)");separator(privacy_menu);
        add_menu(privacy_menu,ID_HISTORY_CLEAR,L"Clear local history");add_menu(privacy_menu,ID_CLEAR_DATA,L"Clear WebView2 browsing data...");
        SetMenu(window,menu);
    }
    void populate_menu(HMENU m){
        if(m==bookmarks_menu){
            reset_menu(m);auto r=page_record();
            bool exists=std::any_of(state.bookmarks.begin(),state.bookmarks.end(),[&](const auto& p){return p.url==r.url;});
            add_menu(m,ID_BOOKMARK,exists?L"Remove current bookmark	Ctrl+D":L"Bookmark current page	Ctrl+D");
            EnableMenuItem(m,ID_BOOKMARK,MF_BYCOMMAND|(antariksa::persistable(r.url)?MF_ENABLED:MF_GRAYED));
            add_menu(m,ID_BOOKMARK_CLEAR,L"Clear all bookmarks...");separator(m);
            bookmark_menu_rows=state.bookmarks;
            if(bookmark_menu_rows.empty())AppendMenuW(m,MF_STRING|MF_GRAYED,0,L"No bookmarks");
            for(size_t i=0;i<bookmark_menu_rows.size();++i)add_menu(m,ID_BOOKMARK_BASE+static_cast<UINT>(i),menu_label(bookmark_menu_rows[i]).c_str());
        }else if(m==history_menu){
            reset_menu(m);add_menu(m,ID_HISTORY_TOGGLE,L"Save local history (opt-in)");
            CheckMenuItem(m,ID_HISTORY_TOGGLE,MF_BYCOMMAND|(state.remember_history?MF_CHECKED:MF_UNCHECKED));
            add_menu(m,ID_HISTORY_CLEAR,L"Clear local history");separator(m);
            history_menu_rows=state.history;
            if(history_menu_rows.empty())AppendMenuW(m,MF_STRING|MF_GRAYED,0,L"No saved history");
            for(size_t i=0;i<history_menu_rows.size();++i)add_menu(m,ID_HISTORY_BASE+static_cast<UINT>(i),menu_label(history_menu_rows[i]).c_str());
        }else if(m==tab_menu){
            reset_menu(m);add_menu(m,ID_NEW,L"New tab	Ctrl+T");add_menu(m,ID_CLOSE,L"Close tab	Ctrl+W");
            add_menu(m,ID_REOPEN,L"Reopen closed tab	Ctrl+Shift+T");add_menu(m,ID_UNLOAD,L"Unload inactive tabs...");
            separator(m);recent_menu_rows=recent;
            for(size_t i=0;i<recent_menu_rows.size();++i)add_menu(m,ID_RECENT_BASE+static_cast<UINT>(i),menu_label(recent_menu_rows[i]).c_str());
            EnableMenuItem(m,ID_REOPEN,MF_BYCOMMAND|(recent.empty()?MF_GRAYED:MF_ENABLED));
        }else if(m==privacy_menu){
            CheckMenuItem(m,ID_HISTORY_TOGGLE,MF_BYCOMMAND|(state.remember_history?MF_CHECKED:MF_UNCHECKED));
            CheckMenuItem(m,ID_RESTORE_TOGGLE,MF_BYCOMMAND|(state.restore_session?MF_CHECKED:MF_UNCHECKED));
        }else if(m==search_menu){
            CheckMenuRadioItem(m,ID_PROFILE_ULTRA,ID_PROFILE_BALANCED,state.memory=="ultra"?ID_PROFILE_ULTRA:state.memory=="low"?ID_PROFILE_LOW:ID_PROFILE_BALANCED,MF_BYCOMMAND);
            CheckMenuRadioItem(m,ID_CRAWL_12,ID_CRAWL_100,state.crawl_pages==12?ID_CRAWL_12:state.crawl_pages==50?ID_CRAWL_50:ID_CRAWL_100,MF_BYCOMMAND);
            EnableMenuItem(m,ID_CRAWL_CANCEL,MF_BYCOMMAND|(crawl_process?MF_ENABLED:MF_GRAYED));
        }
    }
    void bookmark(){
        auto record=page_record();
        if(!antariksa::persistable(record.url)){message(L"Bookmarks require a non-loopback HTTP(S) page.");return;}
        bool added=antariksa::toggle_bookmark(state,record);changed();message(added?L"Bookmark saved.":L"Bookmark removed.");
    }
    void reopen(size_t i=0){
        if(i>=recent.size()||tabs.size()>=MAX_TABS)return;
        auto record=recent[i];recent.erase(recent.begin()+i);
        new_tab(wide(record.url));
    }
    void unload_inactive(){
        size_t count=0;for(size_t i=0;i<tabs.size();++i)if(i!=active&&tabs[i]->controller)++count;
        if(!count){message(L"No loaded background tabs.");return;}
        if(MessageBoxW(window,L"Unload background tabs to release their WebView controllers? Forms, page history, media and active downloads in those tabs may be lost. Selecting a tab reloads its last address.",L"Unload inactive tabs",MB_OKCANCEL|MB_ICONWARNING)!=IDOK)return;
        for(size_t i=0;i<tabs.size();++i){
            auto& t=tabs[i];if(i==active||!t->controller)continue;
            if(!t->location.empty())t->pending=t->location;
            capture_console(t,false);t->controller->Close();t->controller.Reset();t->view.Reset();t->console_events.Reset();t->console_subscribed=false;t->capture=false;t->attaching=false;
            label(t);
        }
        message(L"Inactive WebView controllers released. Tabs will reload on selection.");
    }
    void zoom(int change){
        auto t=current();if(!t||!t->controller)return;double factor=1.0;t->controller->get_ZoomFactor(&factor);
        factor=change==0?1.0:std::clamp(factor+0.1*change,0.5,3.0);
        if(SUCCEEDED(t->controller->put_ZoomFactor(factor)))message(L"Zoom: "+std::to_wstring(static_cast<int>(factor*100+0.5))+L"%");
    }
    void downloads(){
        auto t=current();ComPtr<ICoreWebView2_9> view;
        if(!t||!t->view||FAILED(t->view.As(&view))||FAILED(view->OpenDefaultDownloadDialog()))message(L"Download dialog unavailable in this runtime.");
    }
    void clear_data(){
        if(clearing_data)return;
        auto t=current();ComPtr<ICoreWebView2_13> web13;ComPtr<ICoreWebView2Profile> profile;ComPtr<ICoreWebView2Profile2> profile2;
        if(!t||!t->view||FAILED(t->view.As(&web13))||FAILED(web13->get_Profile(&profile))||FAILED(profile.As(&profile2))){
            message(L"Browsing-data clearing unavailable in this runtime.");return;
        }
        if(MessageBoxW(window,L"Clear WebView2 cookies, cache, browsing data and Antarikṣa history? This can sign you out. Bookmarks and the Akṣaya index are retained. Open pages may recreate site data.",L"Clear browsing data",MB_OKCANCEL|MB_ICONWARNING)!=IDOK)return;
        state.history.clear();state.session.clear();state.restore_session=false;recent.clear();changed();save_now();
        clearing_data=true;
        HRESULT hr=profile2->ClearBrowsingDataAll(Callback<ICoreWebView2ClearBrowsingDataCompletedHandler>(
            [this](HRESULT result)->HRESULT{clearing_data=false;if(!closed) message(SUCCEEDED(result)?L"Browsing data cleared.":L"Local history cleared; runtime data clearing failed.");return S_OK;}).Get());
        if(FAILED(hr)){clearing_data=false;message(L"Local history cleared; runtime data clearing failed.");}
    }
    bool launch(const std::vector<std::wstring>& args,Handle& process,Handle* output=nullptr,bool capture_errors=false){
        bool capture=output!=nullptr;
        auto exe=dir/L"akshaya-search.exe";if(!fs::exists(exe))return false;
        if(!job)return false;
        SECURITY_ATTRIBUTES sa{sizeof(sa),nullptr,TRUE};
        Handle read,write,nul_in(CreateFileW(L"NUL",GENERIC_READ,FILE_SHARE_READ|FILE_SHARE_WRITE,&sa,OPEN_EXISTING,0,nullptr)),
            nul_out(CreateFileW(L"NUL",GENERIC_WRITE,FILE_SHARE_READ|FILE_SHARE_WRITE,&sa,OPEN_EXISTING,0,nullptr));
        if(!nul_in||!nul_out)return false;
        if(capture){HANDLE a=nullptr,b=nullptr;if(!CreatePipe(&a,&b,&sa,4096))return false;read.reset(a);write.reset(b);
            if(!SetHandleInformation(read.value,HANDLE_FLAG_INHERIT,0))return false;}
        STARTUPINFOW si{};si.cb=sizeof(si);si.dwFlags=STARTF_USESTDHANDLES;
        si.hStdInput=nul_in.value;si.hStdOutput=capture?write.value:nul_out.value;si.hStdError=capture&&capture_errors?write.value:nul_out.value;
        std::wstring command=quote(exe.wstring());for(const auto& a:args){command+=L" ";command+=quote(a);}
        PROCESS_INFORMATION pi{};
        if(!CreateProcessW(exe.c_str(),command.data(),nullptr,nullptr,TRUE,CREATE_NO_WINDOW|CREATE_SUSPENDED,
            nullptr,dir.c_str(),&si,&pi))return false;
        Handle thread(pi.hThread),child(pi.hProcess);
        if(!AssignProcessToJobObject(job.value,child.value)){TerminateProcess(child.value,1);return false;}
        if(ResumeThread(thread.value)==DWORD(-1)){TerminateProcess(child.value,1);return false;}
        process.reset(child.value);child.value=nullptr;
        if(capture){output->reset(read.value);read.value=nullptr;}
        return true;
    }
    void start_search(){
        root.clear();boot_output.clear();search_pipe.reset();search_failed=false;started_at=GetTickCount64();
        if(!launch({L"--db",db.wstring(),L"--memory",wide(state.memory),L"serve",L"127.0.0.1:0"},search_process,&search_pipe)){
            search_failed=true;message(L"Missing or unable to start bundled Akṣaya engine. Web navigation remains available.");
        }else message(L"Starting local Akṣaya search ("+wide(state.memory)+L")…");
    }
    void index_site(){
        if(crawl_process){message(L"An indexing task is already running.");return;}
        if(root.empty()){message(L"Start Akṣaya first.");return;}
        auto t=current();auto url=t?t->location:std::wstring{};
        auto u=utf8(url);
        if(!antariksa::persistable(u)||antariksa::starts(u,root)){message(L"Navigate to a public website first.");return;}
        if(MessageBoxW(window,(L"Index up to "+std::to_wstring(state.crawl_pages)+L" publicly crawlable pages from this origin?\n"+url+L"\nRobots.txt and crawl delays are respected.").c_str(),
            L"Index this website",MB_OKCANCEL|MB_ICONQUESTION)!=IDOK)return;
        crawl_output.clear();crawl_pipe.reset();
        if(!launch({L"--db",db.wstring(),L"--memory",wide(state.memory),L"crawl",url,L"--max-pages",std::to_wstring(state.crawl_pages),L"--delay-ms",L"1000"},crawl_process,&crawl_pipe,true)){
            message(L"Could not launch crawler.");return;
        }importing=false;message(L"Indexing site in the background; search remains available.");
    }
    void restart_search(){
        if(crawl_process){message(L"Finish or cancel the active indexing task before restarting search.");return;}
        auto old=root;
        if(search_process){
            TerminateProcess(search_process.value,0);
            if(WaitForSingleObject(search_process.value,1000)!=WAIT_OBJECT_0){message(L"Search process did not stop; try again.");return;}
            search_process.reset();
        }
        for(auto& t:tabs){
            auto location=utf8(t->location.empty()?t->pending:t->location);
            if(!old.empty()&&antariksa::starts(location,old+"/"))navigate(t,L"about:blank");
        }
        start_search();
    }
    void select_profile(const char* profile){
        if(state.memory==profile)return;
        if(crawl_process){message(L"Finish or cancel the active indexing task before changing the profile.");return;}
        state.memory=profile;changed();restart_search();
    }
    void cancel_crawl(){
        if(!crawl_process){message(L"No active indexing task.");return;}
        if(MessageBoxW(window,L"Cancel the indexing task? Committed records remain indexed.",L"Cancel indexing task",MB_OKCANCEL|MB_ICONQUESTION)!=IDOK)return;
        if(TerminateProcess(crawl_process.value,1))message(L"Indexing cancellation requested.");
    }
    static void drain(Handle& pipe,std::string& target,size_t cap){
        if(!pipe)return;
        for(int i=0;i<16;++i){
            DWORD ready=0;if(!PeekNamedPipe(pipe.value,nullptr,0,nullptr,&ready,nullptr)||!ready)break;
            char chunk[1024];DWORD n=0;if(!ReadFile(pipe.value,chunk,std::min<DWORD>(ready,sizeof(chunk)),&n,nullptr)||!n)break;
            target.append(chunk,n);if(target.size()>cap)target.erase(0,target.size()-cap);
        }
    }
    void tick(){
        if(console_dirty)refresh_console();
        if(dirty&&GetTickCount64()-last_save>1000)save_now();
        drain(search_pipe,boot_output,8192);
        if(search_process&&root.empty()){
            auto endpoint=antariksa::local_endpoint(boot_output);
            if(!endpoint.empty()){
                root=std::move(endpoint);message(L"Akṣaya local search ready ("+wide(state.memory)+L").");
                for(auto& t:tabs)if(t->pending==L"about:blank")navigate(t,home());
            }else if(GetTickCount64()-started_at>15000){
                TerminateProcess(search_process.value,1);search_failed=true;message(L"Akṣaya startup timed out; use Akṣaya > Restart local search.");
            }
        }
        if(search_process&&WaitForSingleObject(search_process.value,0)==WAIT_OBJECT_0){
            auto old=root;
            search_process.reset();search_pipe.reset();root.clear();search_failed=true;
            for(auto& t:tabs)if(!old.empty()&&antariksa::starts(utf8(t->location.empty()?t->pending:t->location),old+"/"))navigate(t,L"about:blank");
            message(L"Akṣaya exited. Use Akṣaya > Restart local search.");
        }
        drain(crawl_pipe,crawl_output,16384);
        if(crawl_process&&WaitForSingleObject(crawl_process.value,0)==WAIT_OBJECT_0){
            drain(crawl_pipe,crawl_output,16384);DWORD code=1;GetExitCodeProcess(crawl_process.value,&code);crawl_process.reset();crawl_pipe.reset();
            if(importing){message(code==0?L"Import completed; open the index dashboard.":L"Import failed or was cancelled.");importing=false;}
            else if(code==0){
                auto at=crawl_output.rfind("CrawlStats");
                message(at==std::string::npos?L"Crawl finished; search the index.":wide(crawl_output.substr(at,380)));
            }else message(L"Crawl failed or was cancelled; completed index records are retained.");
        }
    }
    void search_status(){
        std::wstring status_text=L"Profile: "+wide(state.memory)+L"\nCrawl budget: "+std::to_wstring(state.crawl_pages)+L" pages\n";
        status_text+=root.empty()?L"Local engine is not ready.":L"Local engine: "+wide(root);
        status_text+=crawl_process?L"\nIndexing worker: running":L"\nIndexing worker: idle";
        MessageBoxW(window,status_text.c_str(),L"Akṣaya search status",MB_OK|MB_ICONINFORMATION);
    }
    void open_file(){
        wchar_t path[32768]={};OPENFILENAMEW f{};f.lStructSize=sizeof(f);f.hwndOwner=window;f.lpstrFile=path;f.nMaxFile=32768;
        f.lpstrFilter=L"Web documents\0*.html;*.htm;*.svg;*.txt\0All files\0*.*\0";f.Flags=OFN_FILEMUSTEXIST|OFN_NOCHANGEDIR;
        if(GetOpenFileNameW(&f)){
            std::wstring uri(65536,L'\0');DWORD cap=static_cast<DWORD>(uri.size());
            if(SUCCEEDED(UrlCreateFromPathW(path,uri.data(),&cap,0))){uri.resize(wcslen(uri.c_str()));navigate(current(),uri);}
            else message(L"Unable to create local file URL.");
        }
    }
    void attach(const std::shared_ptr<Tab>& tab) {
        if(!environment||!tab||tab->closed||tab->controller||tab->attaching)return;
        tab->attaching=true;
        HRESULT creation=environment->CreateCoreWebView2Controller(window,Callback<ICoreWebView2CreateCoreWebView2ControllerCompletedHandler>(
            [this,weak=std::weak_ptr<Tab>(tab)](HRESULT result,ICoreWebView2Controller* controller)->HRESULT{
                auto t=weak.lock();if(!t||t->closed||closed){if(controller)controller->Close();return S_OK;}
                t->attaching=false;
                if(FAILED(result)||!controller){message(L"WebView creation failed; reselect this tab to retry.");return S_OK;}
                t->controller=controller;controller->get_CoreWebView2(&t->view);
                if(!t->view)return S_OK;
                ComPtr<ICoreWebView2Settings> settings;t->view->get_Settings(&settings);
                if(settings){settings->put_IsScriptEnabled(TRUE);settings->put_AreDevToolsEnabled(TRUE);
                    settings->put_AreHostObjectsAllowed(FALSE);settings->put_IsWebMessageEnabled(FALSE);
                    settings->put_AreDefaultScriptDialogsEnabled(TRUE);}
                EventRegistrationToken token{};
                t->view->add_NavigationStarting(Callback<ICoreWebView2NavigationStartingEventHandler>(
                    [weak](ICoreWebView2*,ICoreWebView2NavigationStartingEventArgs* a)->HRESULT{
                        LPWSTR p=nullptr;if(SUCCEEDED(a->get_Uri(&p))&&p){
                            auto u=utf8(p);CoTaskMemFree(p);
                            auto tab=weak.lock();
                            if(!tab||tab->closed){a->put_Cancel(TRUE);return S_OK;}
                            if(antariksa::safe_http(u))tab->allow_file=false;
                            else if(!(antariksa::starts(u,"file:///")&&tab->allow_file)&&u!="about:blank"){a->put_Cancel(TRUE);tab->loading=false;return S_OK;}
                            tab->loading=true;++tab->generation;
                        }return S_OK;
                    }).Get(),&token);
                t->view->add_SourceChanged(Callback<ICoreWebView2SourceChangedEventHandler>(
                    [this,weak](ICoreWebView2* sender,ICoreWebView2SourceChangedEventArgs*)->HRESULT{
                        auto t=weak.lock();if(!t||t->closed||closed||sender!=t->view.Get())return S_OK;LPWSTR p=nullptr;
                        if(SUCCEEDED(sender->get_Source(&p))&&p){t->location=p;CoTaskMemFree(p);}
                        if(state.restore_session)changed();if(t==current())refresh();return S_OK;
                    }).Get(),&token);
                t->view->add_DocumentTitleChanged(Callback<ICoreWebView2DocumentTitleChangedEventHandler>(
                    [this,weak](ICoreWebView2* sender,IUnknown*)->HRESULT{
                        auto t=weak.lock();if(!t||t->closed||closed||sender!=t->view.Get())return S_OK;LPWSTR p=nullptr;
                        if(SUCCEEDED(sender->get_DocumentTitle(&p))&&p){t->title=*p?p:L"New tab";CoTaskMemFree(p);}label(t);return S_OK;
                    }).Get(),&token);
                t->view->add_NavigationCompleted(Callback<ICoreWebView2NavigationCompletedEventHandler>(
                    [this,weak](ICoreWebView2* sender,ICoreWebView2NavigationCompletedEventArgs* a)->HRESULT{
                        auto tab=weak.lock();if(!tab||tab->closed||closed||sender!=tab->view.Get())return S_OK;
                        BOOL ok=FALSE;a->get_IsSuccess(&ok);tab->loading=false;
                        if(ok){LPWSTR p=nullptr;if(SUCCEEDED(sender->get_DocumentTitle(&p))&&p){tab->title=*p?p:L"New tab";CoTaskMemFree(p);}record_history(tab);label(tab);}
                        else if(tab==current())message(L"Navigation did not complete.");
                        if(tab->capture)log(tab,std::wstring(ok?L"Loaded: ":L"Navigation failed: ")+tab->location);
                        return S_OK;
                    }).Get(),&token);
                t->view->add_HistoryChanged(Callback<ICoreWebView2HistoryChangedEventHandler>(
                    [this,weak](ICoreWebView2*,IUnknown*)->HRESULT{
                        if(!closed&&weak.lock()==current())refresh();return S_OK;
                    }).Get(),&token);
                t->view->add_NewWindowRequested(Callback<ICoreWebView2NewWindowRequestedEventHandler>(
                    [this](ICoreWebView2*,ICoreWebView2NewWindowRequestedEventArgs* a)->HRESULT{
                        BOOL user=FALSE;a->get_IsUserInitiated(&user);a->put_Handled(TRUE);
                        LPWSTR p=nullptr;if(user&&SUCCEEDED(a->get_Uri(&p))&&p){
                            std::wstring u=p;CoTaskMemFree(p);
                            if(antariksa::safe_http(utf8(u))&&!closed)new_tab(u);
                        }return S_OK;
                    }).Get(),&token);
                t->view->add_PermissionRequested(Callback<ICoreWebView2PermissionRequestedEventHandler>(
                    [](ICoreWebView2*,ICoreWebView2PermissionRequestedEventArgs* a)->HRESULT{
                        a->put_State(COREWEBVIEW2_PERMISSION_STATE_DENY);return S_OK;
                    }).Get(),&token);
                t->controller->add_AcceleratorKeyPressed(Callback<ICoreWebView2AcceleratorKeyPressedEventHandler>(
                    [this](ICoreWebView2Controller*,ICoreWebView2AcceleratorKeyPressedEventArgs* a)->HRESULT{
                        COREWEBVIEW2_KEY_EVENT_KIND kind{};a->get_KeyEventKind(&kind);if(kind!=COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN&&kind!=COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN)return S_OK;
                        UINT key=0;a->get_VirtualKey(&key);UINT id=0;const bool ctrl=(GetKeyState(VK_CONTROL)&0x8000)!=0,alt=(GetKeyState(VK_MENU)&0x8000)!=0;
                        if(ctrl&&key=='F')id=ID_FIND_OPEN;else if(key==VK_F3)id=(GetKeyState(VK_SHIFT)&0x8000)?ID_FIND_PREV:ID_FIND_NEXT;else if(key==VK_ESCAPE&&find_open)id=ID_FIND_CLOSE;else if(key==VK_F12)id=ID_DEV;else if(ctrl&&key=='L')id=ID_FOCUS;else if(ctrl&&key=='T')id=(GetKeyState(VK_SHIFT)&0x8000)?ID_REOPEN:ID_NEW;
                        else if(ctrl&&key=='W')id=ID_CLOSE;else if(ctrl&&key=='D')id=ID_BOOKMARK;
                        else if(ctrl&&key=='J')id=(GetKeyState(VK_SHIFT)&0x8000)?ID_CONSOLE:ID_DOWNLOADS;else if(ctrl&&key=='I'&&(GetKeyState(VK_SHIFT)&0x8000))id=ID_DEV;else if(ctrl&&key=='0')id=ID_ZOOM_RESET;
                        else if(ctrl&&(key==VK_OEM_PLUS||key==VK_ADD))id=ID_ZOOM_IN;
                        else if(ctrl&&(key==VK_OEM_MINUS||key==VK_SUBTRACT))id=ID_ZOOM_OUT;
                        else if(key==VK_F5||(ctrl&&key=='R'))id=ID_RELOAD;
                        else if(alt&&key==VK_LEFT)id=ID_BACK;else if(alt&&key==VK_RIGHT)id=ID_FORWARD;else if(ctrl&&key=='O')id=ID_OPEN;
                        if(id){a->put_Handled(TRUE);PostMessageW(window,WM_COMMAND,id,0);}return S_OK;
                    }).Get(),&token);
                navigate(t,t->pending);layout();refresh();if(t==current())capture_console(t,console_visible);return S_OK;
            }).Get());
        if(FAILED(creation)){tab->attaching=false;message(L"WebView creation failed.");}
    }
    void new_tab(const std::wstring& url=L"",bool activate=true,const std::wstring& title=L"New tab"){
        if(tabs.size()>=MAX_TABS){message(L"Tab limit reached (12). Close a tab to reduce memory use.");return;}
        auto t=std::make_shared<Tab>();t->pending=url.empty()?home():url;t->title=title.empty()?L"New tab":title;
        tabs.push_back(t);TCITEMW item{};item.mask=TCIF_TEXT;item.pszText=t->title.data();
        TabCtrl_InsertItem(tabs_control,static_cast<int>(tabs.size()-1),&item);
        if(activate)select(tabs.size()-1);
        if(state.restore_session)changed();
    }
    void close_tab(){
        if(tabs.empty())return;auto t=tabs[active];
        antariksa::add_record(recent,page_record(),MAX_TABS);t->closed=true;if(t->controller){t->controller->Close();t->controller.Reset();}
        tabs.erase(tabs.begin()+active);if(state.restore_session)changed();TabCtrl_DeleteItem(tabs_control,static_cast<int>(active));
        if(tabs.empty()){new_tab();return;}select(std::min(active,tabs.size()-1));
    }
    void command(UINT id){
        auto t=current();auto view=t?t->view.Get():nullptr;
        if(id>=ID_BOOKMARK_BASE&&id<ID_BOOKMARK_BASE+bookmark_menu_rows.size()){new_tab(wide(bookmark_menu_rows[id-ID_BOOKMARK_BASE].url));return;}
        if(id>=ID_HISTORY_BASE&&id<ID_HISTORY_BASE+history_menu_rows.size()){new_tab(wide(history_menu_rows[id-ID_HISTORY_BASE].url));return;}
        if(id>=ID_RECENT_BASE&&id<ID_RECENT_BASE+recent_menu_rows.size()){
            auto url=recent_menu_rows[id-ID_RECENT_BASE].url;
            auto i=std::find_if(recent.begin(),recent.end(),[&](const auto& r){return r.url==url;});
            if(i!=recent.end())reopen(static_cast<size_t>(i-recent.begin()));return;
        }
        switch(id){
            case ID_BACK:if(view)view->GoBack();break;
            case ID_FORWARD:if(view)view->GoForward();break;
            case ID_RELOAD:if(view)view->Reload();break;
            case ID_STOP:if(find_open)toggle_find(false);else if(view)view->Stop();break;
            case ID_HOME:if(root.empty())message(L"Akṣaya search not ready.");else navigate(t,home());break;
            case ID_GO:go();break;
            case ID_NEW:new_tab();break;
            case ID_CLOSE:close_tab();break;
            case ID_DEV:if(view)view->OpenDevToolsWindow();else message(L"Renderer is not ready.");break;
            case ID_CONSOLE:toggle_console(!console_visible);break;
            case ID_CONSOLE_HIDE:toggle_console(false);break;
            case ID_EXECUTE:if(console_visible){auto code=text(console_input);SetWindowTextW(console_input,L"");evaluate(code);}break;
            case ID_CONSOLE_CLEAR:if(t){t->console.clear();refresh_console();}break;
            case ID_DOM:evaluate(L"({title:document.title,url:location.href,elementCount:document.querySelectorAll('*').length,links:document.links.length,images:document.images.length})");break;
            case ID_SOURCE:evaluate(L"document.documentElement.outerHTML.slice(0,3500)");break;
            case ID_NETWORK:evaluate(L"performance.getEntriesByType('resource').slice(-12).map(x=>({url:x.name,type:x.initiatorType,ms:Math.round(x.duration)}))");break;
            case ID_LITE:{auto path=dir/L"AntariksaLite.exe";if(reinterpret_cast<INT_PTR>(ShellExecuteW(window,L"open",path.c_str(),nullptr,dir.c_str(),SW_SHOWNORMAL))<=32)message(L"Independent Lite reader not found in package.");break;}
            case ID_FIND_OPEN:toggle_find(true);break;
            case ID_FIND_CLOSE:toggle_find(false);break;
            case ID_FIND_PREV:case ID_FIND_NEXT:find_text(id==ID_FIND_PREV);break;
            case ID_RESOURCE_INFO:resource_info();break;
            case ID_DASHBOARD:search_view("/index");break;
            case ID_PLACES:search_view("/places");break;
            case ID_SHOPPING:search_view("/shopping");break;
            case ID_IMPORT_PAGES:case ID_IMPORT_LISTINGS:import_feed(id==ID_IMPORT_LISTINGS);break;
            case ID_INDEX:index_site();break;
            case ID_OPEN:open_file();break;
            case ID_FOCUS:refresh();SetWindowTextW(edit,t?(t->location.empty()?t->pending:t->location).c_str():L"");SetFocus(edit);SendMessageW(edit,EM_SETSEL,0,-1);break;
            case ID_BOOKMARK:bookmark();break;
            case ID_BOOKMARK_CLEAR:if(MessageBoxW(window,L"Remove all saved bookmarks?",L"Bookmarks",MB_OKCANCEL|MB_ICONQUESTION)==IDOK){state.bookmarks.clear();changed();}break;
            case ID_HISTORY_TOGGLE:state.remember_history=!state.remember_history;if(!state.remember_history)state.history.clear();changed();save_now();message(state.remember_history?L"Local history enabled.":L"Local history disabled and cleared.");break;
            case ID_HISTORY_CLEAR:state.history.clear();recent.clear();changed();save_now();message(L"Local history cleared; WebView2 data is separate.");break;
            case ID_RESTORE_TOGGLE:state.restore_session=!state.restore_session;changed();save_now();message(state.restore_session?L"Session restoration enabled.":L"Session restoration disabled.");break;
            case ID_REOPEN:reopen();break;
            case ID_UNLOAD:unload_inactive();break;
            case ID_ZOOM_IN:zoom(1);break;case ID_ZOOM_OUT:zoom(-1);break;case ID_ZOOM_RESET:zoom(0);break;
            case ID_DOWNLOADS:downloads();break;
            case ID_CLEAR_DATA:clear_data();break;
            case ID_PROFILE_ULTRA:select_profile("ultra");break;case ID_PROFILE_LOW:select_profile("low");break;case ID_PROFILE_BALANCED:select_profile("balanced");break;
            case ID_CRAWL_12:state.crawl_pages=12;changed();break;case ID_CRAWL_50:state.crawl_pages=50;changed();break;case ID_CRAWL_100:state.crawl_pages=100;changed();break;
            case ID_SEARCH_RESTART:restart_search();break;case ID_SEARCH_STATUS:search_status();break;case ID_CRAWL_CANCEL:cancel_crawl();break;
            case ID_ABOUT:MessageBoxW(window,L"Antarikṣa v0.4.0 preview\nNative C++ browser with WebView2 and local Akṣaya Search.\nExperimental; not a security-audited daily browser.",L"About",MB_OK|MB_ICONINFORMATION);break;
        }
    }
    bool initialize(){
        wchar_t exe[32768]={}; if(!GetModuleFileNameW(nullptr,exe,32768))return false;dir=fs::path(exe).parent_path();
        PWSTR local=nullptr;if(FAILED(SHGetKnownFolderPath(FOLDERID_LocalAppData,0,nullptr,&local)))return false;
        data=fs::path(local)/L"Antariksa";CoTaskMemFree(local);fs::create_directories(data);
        db=data/L"search.sqlite";state_path=data/L"browser-state.txt";state=antariksa::load_state(state_path);
        if(!fs::exists(db)&&fs::exists(dir/L"starter.sqlite"))fs::copy_file(dir/L"starter.sqlite",db,fs::copy_options::skip_existing);
        job.reset(CreateJobObjectW(nullptr,nullptr));JOBOBJECT_EXTENDED_LIMIT_INFORMATION limits{};
        limits.BasicLimitInformation.LimitFlags=JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        if(!job||!SetInformationJobObject(job.value,JobObjectExtendedLimitInformation,&limits,sizeof(limits)))return false;
        ui_font=CreateFontW(-16,0,0,0,FW_NORMAL,FALSE,FALSE,FALSE,DEFAULT_CHARSET,0,0,0,0,L"Segoe UI");
        mono_font=CreateFontW(-15,0,0,0,FW_NORMAL,FALSE,FALSE,FALSE,DEFAULT_CHARSET,0,0,0,0,L"Consolas");
        for(auto [id,name]:std::initializer_list<std::pair<UINT,const wchar_t*>>{{ID_BACK,L"Back"},{ID_FORWARD,L"Forward"},{ID_RELOAD,L"Reload"},{ID_HOME,L"Home"},{ID_GO,L"Go"},{ID_NEW,L"+ Tab"},{ID_CLOSE,L"Close"},{ID_CONSOLE,L"Console"},{ID_INDEX,L"Index"},{ID_OPEN,L"Open"},{ID_BOOKMARK,L"Save"},{ID_EXECUTE,L"Run JS"},{ID_DOM,L"DOM"},{ID_SOURCE,L"Source"},{ID_NETWORK,L"Resources"},{ID_CONSOLE_CLEAR,L"Clear"},{ID_CONSOLE_HIDE,L"Hide"},{ID_FIND_PREV,L"Previous"},{ID_FIND_NEXT,L"Next"},{ID_FIND_CLOSE,L"Close"}})font(button(id,name));
        edit=CreateWindowExW(WS_EX_CLIENTEDGE,L"EDIT",L"",WS_CHILD|WS_VISIBLE|WS_TABSTOP|ES_AUTOHSCROLL,0,0,0,0,window,reinterpret_cast<HMENU>(ID_ADDRESS),instance,nullptr);font(edit);
        SendMessageW(edit,EM_SETLIMITTEXT,4096,0);
        SendMessageW(edit,EM_SETCUEBANNER,TRUE,reinterpret_cast<LPARAM>(L"Search Akṣaya or enter an address"));
        SetWindowSubclass(edit,[](HWND h,UINT m,WPARAM w,LPARAM l,UINT_PTR,DWORD_PTR ref)->LRESULT{
            if(m==WM_KEYDOWN&&w==VK_RETURN){PostMessageW(reinterpret_cast<App*>(ref)->window,WM_COMMAND,ID_GO,0);return 0;}
            if(m==WM_CHAR&&w==VK_RETURN)return 0;
            return DefSubclassProc(h,m,w,l);
        },1,reinterpret_cast<DWORD_PTR>(this));
        tabs_control=CreateWindowExW(0,WC_TABCONTROLW,L"",WS_CHILD|WS_VISIBLE|WS_TABSTOP|TCS_OWNERDRAWFIXED|TCS_FIXEDWIDTH,0,0,0,0,window,reinterpret_cast<HMENU>(ID_TABS),instance,nullptr);font(tabs_control);
        status=CreateWindowExW(0,L"STATIC",L"",WS_CHILD|WS_VISIBLE|SS_LEFTNOWORDWRAP,0,0,0,0,window,reinterpret_cast<HMENU>(ID_STATUS),instance,nullptr);font(status);
        console_title=panel_control(L"STATIC",L"Developer console",SS_LEFTNOWORDWRAP);
        console_log=panel_control(L"EDIT",L"",WS_TABSTOP|WS_VSCROLL|ES_MULTILINE|ES_AUTOVSCROLL|ES_READONLY,WS_EX_CLIENTEDGE);
        console_input=panel_control(L"EDIT",L"",WS_TABSTOP|ES_AUTOHSCROLL,WS_EX_CLIENTEDGE);
        for(auto h:{console_log,console_input})SendMessageW(h,WM_SETFONT,reinterpret_cast<WPARAM>(mono_font),TRUE);
        SendMessageW(console_input,EM_SETLIMITTEXT,4096,0);SendMessageW(console_input,EM_SETCUEBANNER,TRUE,reinterpret_cast<LPARAM>(L"JavaScript expression in active page"));
        SetWindowSubclass(console_input,[](HWND h,UINT m,WPARAM w,LPARAM l,UINT_PTR,DWORD_PTR ref)->LRESULT{
            if(m==WM_KEYDOWN&&w==VK_RETURN){PostMessageW(reinterpret_cast<App*>(ref)->window,WM_COMMAND,ID_EXECUTE,0);return 0;}
            if(m==WM_CHAR&&w==VK_RETURN)return 0;return DefSubclassProc(h,m,w,l);
        },1,reinterpret_cast<DWORD_PTR>(this));
        find_input=panel_control(L"EDIT",L"",WS_TABSTOP|ES_AUTOHSCROLL,WS_EX_CLIENTEDGE);
        SendMessageW(find_input,EM_SETLIMITTEXT,256,0);SendMessageW(find_input,EM_SETCUEBANNER,TRUE,reinterpret_cast<LPARAM>(L"Find in page"));
        SetWindowSubclass(find_input,[](HWND h,UINT m,WPARAM w,LPARAM l,UINT_PTR,DWORD_PTR ref)->LRESULT{
            if(m==WM_KEYDOWN&&w==VK_RETURN){PostMessageW(reinterpret_cast<App*>(ref)->window,WM_COMMAND,(GetKeyState(VK_SHIFT)&0x8000)?ID_FIND_PREV:ID_FIND_NEXT,0);return 0;}
            if(m==WM_CHAR&&w==VK_RETURN)return 0;return DefSubclassProc(h,m,w,l);
        },1,reinterpret_cast<DWORD_PTR>(this));
        build_menus();
        if(state.restore_session&&!state.session.empty()){
            auto saved=state.session;for(auto& entry:saved)new_tab(wide(entry.url),false,wide(entry.title));
            select(0);
        }else new_tab();
        start_search();SetTimer(window,ID_TIMER,150,nullptr);
        auto user_data=data/L"WebView2";
        HRESULT hr=CreateCoreWebView2EnvironmentWithOptions(nullptr,user_data.c_str(),nullptr,
            Callback<ICoreWebView2CreateCoreWebView2EnvironmentCompletedHandler>(
                [this](HRESULT result,ICoreWebView2Environment* env)->HRESULT{
                    if(closed)return S_OK;if(FAILED(result)||!env){
                        message(L"WebView2 Runtime unavailable. Install Microsoft Evergreen WebView2 Runtime.");
                        MessageBoxW(window,L"Install the Microsoft Evergreen WebView2 Runtime, then restart Antarikṣa.",L"Rendering runtime missing",MB_ICONERROR);return S_OK;
                    }environment=env;attach(current());return S_OK;
                }).Get());
        if(FAILED(hr)){message(L"WebView2 Runtime unavailable.");MessageBoxW(window,L"Install the Microsoft Evergreen WebView2 Runtime, then restart Antarikṣa.",L"Rendering runtime missing",MB_ICONERROR);}
        return true;
    }
    void shutdown(){closed=true;KillTimer(window,ID_TIMER);if(!state_path.empty())save_now();for(auto& t:tabs){t->closed=true;if(t->controller){t->controller->Close();t->controller.Reset();}}tabs.clear();environment.Reset();job.reset();if(ui_font)DeleteObject(ui_font);if(mono_font)DeleteObject(mono_font);}
};
App app;
LRESULT CALLBACK wnd(HWND h,UINT m,WPARAM w,LPARAM l) {
    switch(m){
        case WM_CREATE:app.window=h;try {if(!app.initialize())throw std::runtime_error("init");}
            catch(...){MessageBoxW(h,L"Antarikṣa could not initialize its local data or process sandbox.",L"Startup error",MB_ICONERROR);return -1;}return 0;
        case WM_SIZE:app.layout();return 0;
        case WM_DRAWITEM:if(antariksa::chrome::draw(*reinterpret_cast<DRAWITEMSTRUCT*>(l),w==ID_GO||w==ID_EXECUTE))return TRUE;break;
        case WM_GETMINMAXINFO:reinterpret_cast<MINMAXINFO*>(l)->ptMinTrackSize={820,480};return 0;
        case WM_COMMAND:app.command(LOWORD(w));return 0;
        case WM_INITMENUPOPUP:app.populate_menu(reinterpret_cast<HMENU>(w));return 0;
        case WM_NOTIFY:if(reinterpret_cast<NMHDR*>(l)->idFrom==ID_TABS&&reinterpret_cast<NMHDR*>(l)->code==TCN_SELCHANGE)
            app.select(static_cast<size_t>(TabCtrl_GetCurSel(app.tabs_control)));return 0;
        case WM_TIMER:if(w==ID_TIMER)app.tick();return 0;
        case WM_DESTROY:app.shutdown();PostQuitMessage(0);return 0;
    }return DefWindowProcW(h,m,w,l);
}
int WINAPI wWinMain(HINSTANCE instance,HINSTANCE,PWSTR cmd,int show){
    if(cmd&&std::wstring(cmd)==L"--self-test")return antariksa::address("rust memory","http://127.0.0.1:1")=="http://127.0.0.1:1/search?q=rust%20memory"?0:1;
    if(FAILED(CoInitializeEx(nullptr,COINIT_APARTMENTTHREADED)))return 1;
    Handle single(CreateMutexW(nullptr,FALSE,L"Local\\AntariksaPreview"));
    if(!single||GetLastError()==ERROR_ALREADY_EXISTS){MessageBoxW(nullptr,L"Antarikṣa is already running.",L"Antarikṣa",MB_OK);CoUninitialize();return 1;}
    INITCOMMONCONTROLSEX controls{sizeof(controls),ICC_TAB_CLASSES|ICC_STANDARD_CLASSES};InitCommonControlsEx(&controls);
    app.instance=instance;WNDCLASSW wc{};wc.lpfnWndProc=wnd;wc.hInstance=instance;wc.lpszClassName=L"AntariksaBrowser";
    wc.hCursor=LoadCursorW(nullptr,IDC_ARROW);wc.hbrBackground=reinterpret_cast<HBRUSH>(COLOR_WINDOW+1);
    RegisterClassW(&wc);HWND h=CreateWindowExW(0,wc.lpszClassName,L"Antarikṣa",WS_OVERLAPPEDWINDOW,
        CW_USEDEFAULT,CW_USEDEFAULT,1200,820,nullptr,nullptr,instance,nullptr);
    if(!h){CoUninitialize();return 1;}
    ACCEL keys[]={{FVIRTKEY|FCONTROL,'F',ID_FIND_OPEN},{FVIRTKEY,VK_F3,ID_FIND_NEXT},{FVIRTKEY|FSHIFT,VK_F3,ID_FIND_PREV},{FVIRTKEY|FCONTROL,'L',ID_FOCUS},{FVIRTKEY|FCONTROL,'T',ID_NEW},{FVIRTKEY|FCONTROL,'W',ID_CLOSE},
        {FVIRTKEY|FCONTROL,'R',ID_RELOAD},{FVIRTKEY|FCONTROL,'O',ID_OPEN},{FVIRTKEY|FCONTROL,'D',ID_BOOKMARK},
        {FVIRTKEY|FCONTROL,'J',ID_DOWNLOADS},{FVIRTKEY|FCONTROL|FSHIFT,'J',ID_CONSOLE},{FVIRTKEY|FCONTROL|FSHIFT,'I',ID_DEV},{FVIRTKEY|FCONTROL|FSHIFT,'T',ID_REOPEN},{FVIRTKEY|FCONTROL,'0',ID_ZOOM_RESET},
        {FVIRTKEY|FCONTROL,VK_OEM_PLUS,ID_ZOOM_IN},{FVIRTKEY|FCONTROL,VK_OEM_MINUS,ID_ZOOM_OUT},{FVIRTKEY,VK_F12,ID_DEV},{FVIRTKEY,VK_F5,ID_RELOAD},
        {FVIRTKEY|FALT,VK_LEFT,ID_BACK},{FVIRTKEY|FALT,VK_RIGHT,ID_FORWARD},{FVIRTKEY,VK_ESCAPE,ID_STOP}};
    HACCEL accel=CreateAcceleratorTableW(keys,static_cast<int>(sizeof(keys)/sizeof(keys[0])));
    ShowWindow(h,show);UpdateWindow(h);MSG msg{};int result;
    while((result=GetMessageW(&msg,nullptr,0,0))>0){if(!TranslateAcceleratorW(h,accel,&msg)){TranslateMessage(&msg);DispatchMessageW(&msg);}}
    DestroyAcceleratorTable(accel);CoUninitialize();return result<0?1:static_cast<int>(msg.wParam);
}
