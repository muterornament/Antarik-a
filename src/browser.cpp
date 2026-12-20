#include <windows.h>
#include <commctrl.h>
#include <commdlg.h>
#include <shlobj.h>
#include <shlwapi.h>
#include <wrl.h>
#include <WebView2.h>
#include <filesystem>
#include <memory>
#include <vector>
#include <string>
#include <algorithm>
#include <stdexcept>
#include "navigation.hpp"

using Microsoft::WRL::Callback;
using Microsoft::WRL::ComPtr;
namespace fs=std::filesystem;
enum : UINT { ID_BACK=101,ID_FORWARD,ID_RELOAD,ID_HOME,ID_GO,ID_NEW,ID_CLOSE,ID_DEV,ID_INDEX,ID_OPEN,
              ID_ADDRESS,ID_TABS,ID_STATUS,ID_FOCUS,ID_STOP,ID_TIMER=201 };
constexpr size_t MAX_TABS=12;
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
struct Tab {
    ComPtr<ICoreWebView2Controller> controller;
    ComPtr<ICoreWebView2> view;
    std::wstring title=L"New tab",pending=L"about:blank",location;
    bool closed=false,allow_file=false;
    ~Tab(){if(controller)controller->Close();}
};
struct App {
    HWND window=nullptr,edit=nullptr,tabs_control=nullptr,status=nullptr;
    HINSTANCE instance=nullptr;
    std::vector<std::pair<UINT,HWND>> buttons;
    std::vector<std::shared_ptr<Tab>> tabs;
    size_t active=0;
    ComPtr<ICoreWebView2Environment> environment;
    fs::path dir,data,db;
    Handle job,search_process,crawl_process,search_pipe;
    std::string root,boot_output;
    bool closed=false,search_failed=false;
    std::shared_ptr<Tab> current(){return active<tabs.size()?tabs[active]:nullptr;}
    void message(const std::wstring& s){if(status)SetWindowTextW(status,s.c_str());}
    HWND button(UINT id,const wchar_t* name) {
        HWND h=CreateWindowExW(0,L"BUTTON",name,WS_CHILD|WS_VISIBLE|WS_TABSTOP|BS_PUSHBUTTON,
            0,0,0,0,window,reinterpret_cast<HMENU>(static_cast<UINT_PTR>(id)),instance,nullptr);
        buttons.push_back({id,h});return h;
    }
    HWND find(UINT id){for(auto [i,w]:buttons)if(i==id)return w;return nullptr;}
    void font(HWND h){SendMessageW(h,WM_SETFONT,reinterpret_cast<WPARAM>(GetStockObject(DEFAULT_GUI_FONT)),TRUE);}
    void layout(){
        if(!edit)return; RECT r{}; GetClientRect(window,&r);int w=r.right,h=r.bottom,x=8;
        for(UINT id:{ID_BACK,ID_FORWARD,ID_RELOAD,ID_HOME}){MoveWindow(find(id),x,8,66,30,TRUE);x+=70;}
        const int right=6*72+8;int aw=std::max(120,w-x-right);
        MoveWindow(edit,x,8,aw,30,TRUE);x+=aw+4;
        for(UINT id:{ID_GO,ID_NEW,ID_CLOSE,ID_DEV,ID_INDEX,ID_OPEN}){MoveWindow(find(id),x,8,68,30,TRUE);x+=72;}
        MoveWindow(tabs_control,8,44,std::max(0,w-16),29,TRUE);
        MoveWindow(status,8,std::max(80,h-25),std::max(0,w-16),22,TRUE);
        RECT bounds{0,76,w,std::max(76,h-28)};
        for(size_t i=0;i<tabs.size();++i)if(tabs[i]->controller){
            tabs[i]->controller->put_Bounds(bounds);
            tabs[i]->controller->put_IsVisible(i==active?TRUE:FALSE);
        }
    }
    void refresh() {
        auto t=current(); if(!t)return;
        SetWindowTextW(edit,t->location.c_str());
        SetWindowTextW(window,(t->title+L" — Antarikṣa").c_str());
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
        if(i>=tabs.size())return;active=i;TabCtrl_SetCurSel(tabs_control,static_cast<int>(i));layout();refresh();
    }
    std::wstring home()const{return root.empty()?L"about:blank":wide(root+"/");}
    void navigate(std::shared_ptr<Tab> t,const std::wstring& target){
        if(!t||target.empty())return;t->pending=target;
        t->allow_file=antariksa::starts(utf8(target),"file:///");
        if(t->view){if(FAILED(t->view->Navigate(target.c_str())))message(L"Navigation failed.");}
    }
    void go(){
        auto value=utf8(text(edit));if(value.size()>4096){message(L"Address too long.");return;}
        auto target=antariksa::address(value,root);
        if(target.empty()){message(L"Akṣaya is not ready, or the URL scheme is unsupported.");return;}
        navigate(current(),wide(target));
    }
    bool launch(const std::vector<std::wstring>& args,Handle& process,bool capture){
        auto exe=dir/L"akshaya-search.exe";if(!fs::exists(exe))return false;
        if(!job)return false;
        SECURITY_ATTRIBUTES sa{sizeof(sa),nullptr,TRUE};
        Handle read,write,nul_in(CreateFileW(L"NUL",GENERIC_READ,FILE_SHARE_READ|FILE_SHARE_WRITE,&sa,OPEN_EXISTING,0,nullptr)),
            nul_out(CreateFileW(L"NUL",GENERIC_WRITE,FILE_SHARE_READ|FILE_SHARE_WRITE,&sa,OPEN_EXISTING,0,nullptr));
        if(!nul_in||!nul_out)return false;
        if(capture){HANDLE a=nullptr,b=nullptr;if(!CreatePipe(&a,&b,&sa,4096))return false;read.reset(a);write.reset(b);
            if(!SetHandleInformation(read.value,HANDLE_FLAG_INHERIT,0))return false;}
        STARTUPINFOW si{};si.cb=sizeof(si);si.dwFlags=STARTF_USESTDHANDLES;
        si.hStdInput=nul_in.value;si.hStdOutput=capture?write.value:nul_out.value;si.hStdError=nul_out.value;
        std::wstring command=quote(exe.wstring());for(const auto& a:args){command+=L" ";command+=quote(a);}
        PROCESS_INFORMATION pi{};
        if(!CreateProcessW(exe.c_str(),command.data(),nullptr,nullptr,TRUE,CREATE_NO_WINDOW|CREATE_SUSPENDED,
            nullptr,dir.c_str(),&si,&pi))return false;
        Handle thread(pi.hThread),child(pi.hProcess);
        if(!AssignProcessToJobObject(job.value,child.value)){TerminateProcess(child.value,1);return false;}
        if(ResumeThread(thread.value)==DWORD(-1)){TerminateProcess(child.value,1);return false;}
        process.reset(child.value);child.value=nullptr;
        if(capture){search_pipe.reset(read.value);read.value=nullptr;}
        return true;
    }
    void start_search(){
        if(!launch({L"--db",db.wstring(),L"--memory",L"ultra",L"serve",L"127.0.0.1:0"},search_process,true)){
            search_failed=true;message(L"Missing or unable to start bundled Akṣaya engine. Web navigation remains available.");
        }else message(L"Starting local Akṣaya search…");
    }
    void index_site(){
        if(crawl_process){message(L"A crawl is already running.");return;}
        if(root.empty()){message(L"Start Akṣaya first.");return;}
        auto t=current();auto url=t?t->location:std::wstring{};
        auto u=utf8(url);
        if(!antariksa::http(u)||antariksa::starts(u,root)){message(L"Navigate to a public website first.");return;}
        if(MessageBoxW(window,(L"Index up to 12 publicly crawlable pages from this origin?\n"+url+L"\nRobots.txt and crawl delays are respected.").c_str(),
            L"Index this website",MB_OKCANCEL|MB_ICONQUESTION)!=IDOK)return;
        if(!launch({L"--db",db.wstring(),L"--memory",L"ultra",L"crawl",url,L"--max-pages",L"12",L"--delay-ms",L"1000"},crawl_process,false)){
            message(L"Could not launch crawler.");return;
        }message(L"Indexing site in the background; search remains available.");
    }
    void tick(){
        if(search_pipe&&root.empty()){
            DWORD ready=0;if(PeekNamedPipe(search_pipe.value,nullptr,0,nullptr,&ready,nullptr)&&ready){
                char chunk[1024];DWORD n=0;if(ReadFile(search_pipe.value,chunk,std::min<DWORD>(ready,sizeof(chunk)),&n,nullptr))boot_output.append(chunk,n);
                auto start=boot_output.find("http://127.0.0.1:");
                if(start!=std::string::npos){
                    size_t a=start+std::string_view("http://127.0.0.1:").size(),b=a;while(b<boot_output.size()&&boot_output[b]>='0'&&boot_output[b]<='9')++b;
                    if(b>a&&b<boot_output.size()&&b-a<=5){
                        const int port=std::stoi(boot_output.substr(a,b-a));
                        if(port>0&&port<=65535){
                            root="http://127.0.0.1:"+std::to_string(port);search_pipe.reset();
                            message(L"Akṣaya local search ready. Starter index only; use Index on public sites.");
                            for(auto& t:tabs)if(t->pending==L"about:blank")navigate(t,home());
                        }
                    }
                }
                if(boot_output.size()>8192){search_pipe.reset();search_failed=true;message(L"Akṣaya startup response invalid.");}
            }
        }
        if(search_process&&WaitForSingleObject(search_process.value,0)==WAIT_OBJECT_0){
            search_process.reset();search_pipe.reset();root.clear();search_failed=true;
            message(L"Akṣaya exited. Restart Antarikṣa to relaunch local search.");
        }
        if(crawl_process&&WaitForSingleObject(crawl_process.value,0)==WAIT_OBJECT_0){
            DWORD code=1;GetExitCodeProcess(crawl_process.value,&code);crawl_process.reset();
            message(code==0?L"Crawl finished. Search the index to see available pages.":L"Crawl failed; check site availability and robots policy.");
        }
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
        if(!environment||tab->closed)return;
        environment->CreateCoreWebView2Controller(window,Callback<ICoreWebView2CreateCoreWebView2ControllerCompletedHandler>(
            [this,weak=std::weak_ptr<Tab>(tab)](HRESULT result,ICoreWebView2Controller* controller)->HRESULT{
                auto t=weak.lock();if(!t||t->closed||closed){if(controller)controller->Close();return S_OK;}
                if(FAILED(result)||!controller){message(L"WebView creation failed.");return S_OK;}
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
                            if(antariksa::http(u))tab->allow_file=false;
                            else if(!(antariksa::starts(u,"file:///")&&tab->allow_file)&&u!="about:blank")a->put_Cancel(TRUE);
                        }return S_OK;
                    }).Get(),&token);
                t->view->add_SourceChanged(Callback<ICoreWebView2SourceChangedEventHandler>(
                    [this,weak](ICoreWebView2* sender,ICoreWebView2SourceChangedEventArgs*)->HRESULT{
                        auto t=weak.lock();if(!t||t->closed||closed)return S_OK;LPWSTR p=nullptr;
                        if(SUCCEEDED(sender->get_Source(&p))&&p){t->location=p;CoTaskMemFree(p);}
                        if(t==current())refresh();return S_OK;
                    }).Get(),&token);
                t->view->add_DocumentTitleChanged(Callback<ICoreWebView2DocumentTitleChangedEventHandler>(
                    [this,weak](ICoreWebView2* sender,IUnknown*)->HRESULT{
                        auto t=weak.lock();if(!t||t->closed||closed)return S_OK;LPWSTR p=nullptr;
                        if(SUCCEEDED(sender->get_DocumentTitle(&p))&&p){t->title=*p?p:L"New tab";CoTaskMemFree(p);}label(t);return S_OK;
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
                            if(antariksa::http(utf8(u))&&!closed)new_tab(u);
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
                        if(key==VK_F12)id=ID_DEV;else if(ctrl&&key=='L')id=ID_FOCUS;else if(ctrl&&key=='T')id=ID_NEW;
                        else if(ctrl&&key=='W')id=ID_CLOSE;else if(key==VK_F5||(ctrl&&key=='R'))id=ID_RELOAD;
                        else if(alt&&key==VK_LEFT)id=ID_BACK;else if(alt&&key==VK_RIGHT)id=ID_FORWARD;else if(ctrl&&key=='O')id=ID_OPEN;
                        if(id){a->put_Handled(TRUE);PostMessageW(window,WM_COMMAND,id,0);}return S_OK;
                    }).Get(),&token);
                navigate(t,t->pending);layout();refresh();return S_OK;
            }).Get());
    }
    void new_tab(const std::wstring& url=L""){
        if(tabs.size()>=MAX_TABS){message(L"Tab limit reached (12). Close a tab to reduce memory use.");return;}
        auto t=std::make_shared<Tab>();t->pending=url.empty()?home():url;
        tabs.push_back(t);TCITEMW item{};item.mask=TCIF_TEXT;item.pszText=const_cast<wchar_t*>(L"New tab");
        TabCtrl_InsertItem(tabs_control,static_cast<int>(tabs.size()-1),&item);select(tabs.size()-1);attach(t);
    }
    void close_tab(){
        if(tabs.empty())return;auto t=tabs[active];t->closed=true;if(t->controller){t->controller->Close();t->controller.Reset();}
        tabs.erase(tabs.begin()+active);TabCtrl_DeleteItem(tabs_control,static_cast<int>(active));
        if(tabs.empty()){new_tab();return;}select(std::min(active,tabs.size()-1));
    }
    void command(UINT id){
        auto t=current();auto view=t?t->view.Get():nullptr;
        switch(id){
            case ID_BACK:if(view)view->GoBack();break;
            case ID_FORWARD:if(view)view->GoForward();break;
            case ID_RELOAD:if(view)view->Reload();break;
            case ID_STOP:if(view)view->Stop();break;
            case ID_HOME:if(root.empty())message(L"Akṣaya search not ready.");else navigate(t,home());break;
            case ID_GO:go();break;
            case ID_NEW:new_tab();break;
            case ID_CLOSE:close_tab();break;
            case ID_DEV:if(view)view->OpenDevToolsWindow();break;
            case ID_INDEX:index_site();break;
            case ID_OPEN:open_file();break;
            case ID_FOCUS:SetFocus(edit);SendMessageW(edit,EM_SETSEL,0,-1);break;
        }
    }
    bool initialize(){
        wchar_t exe[32768]={}; if(!GetModuleFileNameW(nullptr,exe,32768))return false;dir=fs::path(exe).parent_path();
        PWSTR local=nullptr;if(FAILED(SHGetKnownFolderPath(FOLDERID_LocalAppData,0,nullptr,&local)))return false;
        data=fs::path(local)/L"Antariksa";CoTaskMemFree(local);fs::create_directories(data);
        db=data/L"search.sqlite";
        if(!fs::exists(db)&&fs::exists(dir/L"starter.sqlite"))fs::copy_file(dir/L"starter.sqlite",db,fs::copy_options::skip_existing);
        job.reset(CreateJobObjectW(nullptr,nullptr));JOBOBJECT_EXTENDED_LIMIT_INFORMATION limits{};
        limits.BasicLimitInformation.LimitFlags=JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        if(!job||!SetInformationJobObject(job.value,JobObjectExtendedLimitInformation,&limits,sizeof(limits)))return false;
        for(auto [id,name]:std::initializer_list<std::pair<UINT,const wchar_t*>>{{ID_BACK,L"Back"},{ID_FORWARD,L"Forward"},{ID_RELOAD,L"Reload"},{ID_HOME,L"Home"},{ID_GO,L"Go"},{ID_NEW,L"+ Tab"},{ID_CLOSE,L"Close tab"},{ID_DEV,L"DevTools"},{ID_INDEX,L"Index"},{ID_OPEN,L"Open file"}})font(button(id,name));
        edit=CreateWindowExW(WS_EX_CLIENTEDGE,L"EDIT",L"",WS_CHILD|WS_VISIBLE|WS_TABSTOP|ES_AUTOHSCROLL,0,0,0,0,window,reinterpret_cast<HMENU>(ID_ADDRESS),instance,nullptr);font(edit);
        SendMessageW(edit,EM_SETLIMITTEXT,4096,0);
        SetWindowSubclass(edit,[](HWND h,UINT m,WPARAM w,LPARAM l,UINT_PTR,DWORD_PTR ref)->LRESULT{
            if(m==WM_KEYDOWN&&w==VK_RETURN){PostMessageW(reinterpret_cast<App*>(ref)->window,WM_COMMAND,ID_GO,0);return 0;}
            if(m==WM_CHAR&&w==VK_RETURN)return 0;
            return DefSubclassProc(h,m,w,l);
        },1,reinterpret_cast<DWORD_PTR>(this));
        tabs_control=CreateWindowExW(0,WC_TABCONTROLW,L"",WS_CHILD|WS_VISIBLE|WS_TABSTOP,0,0,0,0,window,reinterpret_cast<HMENU>(ID_TABS),instance,nullptr);font(tabs_control);
        status=CreateWindowExW(0,L"STATIC",L"",WS_CHILD|WS_VISIBLE|SS_LEFTNOWORDWRAP,0,0,0,0,window,reinterpret_cast<HMENU>(ID_STATUS),instance,nullptr);font(status);
        new_tab();start_search();SetTimer(window,ID_TIMER,150,nullptr);
        auto user_data=data/L"WebView2";
        HRESULT hr=CreateCoreWebView2EnvironmentWithOptions(nullptr,user_data.c_str(),nullptr,
            Callback<ICoreWebView2CreateCoreWebView2EnvironmentCompletedHandler>(
                [this](HRESULT result,ICoreWebView2Environment* env)->HRESULT{
                    if(closed)return S_OK;if(FAILED(result)||!env){
                        message(L"WebView2 Runtime unavailable. Install Microsoft Evergreen WebView2 Runtime.");
                        MessageBoxW(window,L"Install the Microsoft Evergreen WebView2 Runtime, then restart Antarikṣa.",L"Rendering runtime missing",MB_ICONERROR);return S_OK;
                    }environment=env;for(auto& t:tabs)attach(t);return S_OK;
                }).Get());
        if(FAILED(hr)){message(L"WebView2 Runtime unavailable.");MessageBoxW(window,L"Install the Microsoft Evergreen WebView2 Runtime, then restart Antarikṣa.",L"Rendering runtime missing",MB_ICONERROR);}
        return true;
    }
    void shutdown(){closed=true;KillTimer(window,ID_TIMER);for(auto& t:tabs){t->closed=true;if(t->controller){t->controller->Close();t->controller.Reset();}}tabs.clear();environment.Reset();job.reset();}
};
App app;
LRESULT CALLBACK wnd(HWND h,UINT m,WPARAM w,LPARAM l) {
    switch(m){
        case WM_CREATE:app.window=h;try {if(!app.initialize())throw std::runtime_error("init");}
            catch(...){MessageBoxW(h,L"Antarikṣa could not initialize its local data or process sandbox.",L"Startup error",MB_ICONERROR);return -1;}return 0;
        case WM_SIZE:app.layout();return 0;
        case WM_GETMINMAXINFO:reinterpret_cast<MINMAXINFO*>(l)->ptMinTrackSize={1000,480};return 0;
        case WM_COMMAND:app.command(LOWORD(w));return 0;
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
    ACCEL keys[]={{FVIRTKEY|FCONTROL,'L',ID_FOCUS},{FVIRTKEY|FCONTROL,'T',ID_NEW},{FVIRTKEY|FCONTROL,'W',ID_CLOSE},
        {FVIRTKEY|FCONTROL,'R',ID_RELOAD},{FVIRTKEY|FCONTROL,'O',ID_OPEN},{FVIRTKEY,VK_F12,ID_DEV},{FVIRTKEY,VK_F5,ID_RELOAD},
        {FVIRTKEY|FALT,VK_LEFT,ID_BACK},{FVIRTKEY|FALT,VK_RIGHT,ID_FORWARD},{FVIRTKEY,VK_ESCAPE,ID_STOP}};
    HACCEL accel=CreateAcceleratorTableW(keys,static_cast<int>(sizeof(keys)/sizeof(keys[0])));
    ShowWindow(h,show);UpdateWindow(h);MSG msg{};int result;
    while((result=GetMessageW(&msg,nullptr,0,0))>0){if(!TranslateAcceleratorW(h,accel,&msg)){TranslateMessage(&msg);DispatchMessageW(&msg);}}
    DestroyAcceleratorTable(accel);CoUninitialize();return result<0?1:static_cast<int>(msg.wParam);
}
