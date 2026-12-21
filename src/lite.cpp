// Independent, native document reader. No Chromium/WebView2 imports.
#include <windows.h>
#include <commctrl.h>
#include <commdlg.h>
#include <shlobj.h>
#include <shlwapi.h>
#include <winhttp.h>
#include <filesystem>
#include <fstream>
#include <thread>
#include <mutex>
#include <memory>
#include <vector>
#include "reader.hpp"
#include "find.hpp"
#include "navigation.hpp"
#include "win_support.hpp"
#include "chrome.hpp"

namespace fs=std::filesystem;
namespace R=antariksa::reader;
struct Internet {
    HINTERNET h=nullptr;
    explicit Internet(HINTERNET handle):h(handle){}
    ~Internet(){if(h)WinHttpCloseHandle(h);}
    Internet(const Internet&)=delete;
    explicit operator bool()const{return h!=nullptr;}
};
struct Result {
    std::wstring url,status;
    std::string body;
    R::Document doc;
    DWORD code=0;
    bool ok=false;
};
std::wstring display(std::string_view s){
    if(s.empty())return {};
    auto n=MultiByteToWideChar(CP_UTF8,0,s.data(),static_cast<int>(s.size()),nullptr,0);
    std::wstring out(n,L'\0');
    if(n)MultiByteToWideChar(CP_UTF8,0,s.data(),static_cast<int>(s.size()),out.data(),n);
    // Win32 edit controls use NUL terminators.
    std::replace(out.begin(),out.end(),L'\0',L'\ufffd');return out;
}
std::wstring lines(std::string_view s){
    auto w=display(s);std::wstring r;r.reserve(w.size()+100);
    for(size_t i=0;i<w.size();++i){if(w[i]==L'\n'&&(i==0||w[i-1]!=L'\r'))r+=L'\r';r+=w[i];}return r;
}
std::wstring query_header(HINTERNET r,DWORD id){
    DWORD bytes=0;WinHttpQueryHeaders(r,id,WINHTTP_HEADER_NAME_BY_INDEX,nullptr,&bytes,WINHTTP_NO_HEADER_INDEX);
    if(!bytes||bytes>32768)return {};
    std::wstring s(bytes/sizeof(wchar_t),L'\0');
    if(!WinHttpQueryHeaders(r,id,WINHTTP_HEADER_NAME_BY_INDEX,s.data(),&bytes,WINHTTP_NO_HEADER_INDEX))return {};
    s.resize(wcslen(s.c_str()));return s;
}
std::wstring resolve(const std::wstring& base,const std::string& href){
    auto value=wide(href);if(value.empty()||!antariksa::safe_text(href))return {};
    if(antariksa::safe_http(href))return value;
    if(href.front()=='#'||!antariksa::safe_http(utf8(base)))return {};
    std::wstring out(8192,L'\0');DWORD n=static_cast<DWORD>(out.size());
    if(FAILED(UrlCombineW(base.c_str(),value.c_str(),out.data(),&n,0)))return {};
    out.resize(wcslen(out.c_str()));return antariksa::safe_http(utf8(out))?out:std::wstring{};
}
Result fetch(std::wstring url){
    Result r;r.url=url;
    auto fail=[&](const wchar_t* s){r.status=s;r.status+=L" (WinHTTP "+std::to_wstring(GetLastError())+L")";return std::move(r);};
    if(!antariksa::safe_http(utf8(url))){r.status=L"Only HTTP(S) URLs are supported.";return r;}
    auto fragment=url.find(L'#');if(fragment!=url.npos)url.resize(fragment);
    URL_COMPONENTSW parts{};parts.dwStructSize=sizeof(parts);
    parts.dwHostNameLength=parts.dwUrlPathLength=parts.dwExtraInfoLength=parts.dwUserNameLength=parts.dwPasswordLength=DWORD(-1);
    if(!WinHttpCrackUrl(url.c_str(),0,0,&parts)||parts.dwUserNameLength||parts.dwPasswordLength)return fail(L"Invalid URL");
    std::wstring host(parts.lpszHostName,parts.dwHostNameLength);
    std::wstring path=parts.dwUrlPathLength?std::wstring(parts.lpszUrlPath,parts.dwUrlPathLength):L"/";
    if(parts.dwExtraInfoLength)path.append(parts.lpszExtraInfo,parts.dwExtraInfoLength);
    Internet session(WinHttpOpen(L"Antariksa-Lite/0.4",antariksa::loopback(utf8(url))?WINHTTP_ACCESS_TYPE_NO_PROXY:WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,WINHTTP_NO_PROXY_NAME,WINHTTP_NO_PROXY_BYPASS,0));
    if(!session)return fail(L"Unable to start network session");
    if(!WinHttpSetTimeouts(session.h,5000,5000,5000,5000))return fail(L"Unable to set connection timeouts");
    Internet connection(WinHttpConnect(session.h,host.c_str(),parts.nPort,0));
    if(!connection)return fail(L"Unable to connect");
    const wchar_t* accept[]={L"text/html",L"text/plain",nullptr};
    Internet request(WinHttpOpenRequest(connection.h,L"GET",path.c_str(),nullptr,WINHTTP_NO_REFERER,accept,
        parts.nScheme==INTERNET_SCHEME_HTTPS?WINHTTP_FLAG_SECURE:0));
    if(!request)return fail(L"Unable to create request");
    DWORD disabled=WINHTTP_DISABLE_COOKIES|WINHTTP_DISABLE_REDIRECTS|WINHTTP_DISABLE_AUTHENTICATION;
    if(!WinHttpSetOption(request.h,WINHTTP_OPTION_DISABLE_FEATURE,&disabled,sizeof(disabled)))return fail(L"Unable to disable cookies, redirects and authentication");
    auto started=GetTickCount64();
    if(!WinHttpSendRequest(request.h,WINHTTP_NO_ADDITIONAL_HEADERS,0,WINHTTP_NO_REQUEST_DATA,0,0,0)||!WinHttpReceiveResponse(request.h,nullptr))return fail(L"Request failed");
    DWORD size=sizeof(r.code);
    if(!WinHttpQueryHeaders(request.h,WINHTTP_QUERY_STATUS_CODE|WINHTTP_QUERY_FLAG_NUMBER,nullptr,&r.code,&size,nullptr))return fail(L"Missing status code");
    if(r.code>=300&&r.code<400){
        auto next=resolve(r.url,utf8(query_header(request.h,WINHTTP_QUERY_LOCATION)));
        r.status=L"HTTP "+std::to_wstring(r.code)+L" — redirect not followed automatically";
        r.doc.title="Redirect";r.doc.text="Select the destination in Links to continue.";
        if(!next.empty()&&!(antariksa::starts(utf8(r.url),"https://")&&antariksa::starts(utf8(next),"http://")))r.doc.links.push_back({utf8(next),utf8(next)});
        r.ok=true;return r;
    }
    auto content_type=R::lower(utf8(query_header(request.h,WINHTTP_QUERY_CONTENT_TYPE)));
    bool plain=antariksa::starts(content_type,"text/plain");
    if(!plain&&!antariksa::starts(content_type,"text/html")&&!antariksa::starts(content_type,"application/xhtml+xml")){
        r.status=L"Unsupported response type: "+display(content_type);return r;
    }
    // Limits cover the bytes stored and parsed, not all operating system buffers.
    char chunk[8192];bool capped=false;
    while(r.body.size()<R::body_limit){
        if(GetTickCount64()-started>20000){capped=true;break;}
        DWORD got=0;auto cap=static_cast<DWORD>(std::min(sizeof(chunk),R::body_limit-r.body.size()));
        if(!WinHttpReadData(request.h,chunk,cap,&got))return fail(L"Read failed");
        if(!got)break;r.body.append(chunk,got);
    }
    if(r.body.size()==R::body_limit)capped=true;
    if(plain){r.doc.title="Text document";r.doc.text=r.body.substr(0,R::text_limit);r.doc.truncated=r.body.size()>R::text_limit;}
    else r.doc=R::parse(r.body);
    r.doc.truncated|=capped;r.ok=true;
    r.status=L"HTTP "+std::to_wstring(r.code)+L"  |  "+std::to_wstring(r.body.size())+L" bytes  |  "+(r.doc.truncated?L"limited":L"complete");
    return r;
}
struct Mailbox {std::mutex mutex;std::unique_ptr<Result> result;};
enum : UINT {BACK=1,FORWARD,RELOAD,HOME,GO,OPEN,SOURCE,LINKS,ADDRESS,BODY,STATUS,INSPECT,FOCUS,COPY_LINK,FIND_OPEN,FIND_NEXT,FIND_PREV,FIND_CLOSE,OUTLINE,INDEX_PAGE,TICK=100};
struct Lite {
    HWND window=nullptr,address=nullptr,body=nullptr,links=nullptr,status=nullptr,heading=nullptr,mode=nullptr,find_input=nullptr;
    HINSTANCE instance=nullptr;HFONT ui=nullptr,reading=nullptr,mono=nullptr;
    std::vector<std::pair<UINT,HWND>> buttons;
    std::vector<std::wstring> destinations,history;size_t pos=0;
    std::shared_ptr<Mailbox> pending;
    Result page;bool source=false,outline=false,find_open=false;
    fs::path dir,data;Handle job,child,pipe;std::string root,startup;ULONGLONG started=0;
    void say(const std::wstring& s){SetWindowTextW(status,s.c_str());}
    HWND control(const wchar_t* cls,const wchar_t* name,DWORD style,UINT id,DWORD ex=0){
        HWND h=CreateWindowExW(ex,cls,name,WS_CHILD|WS_VISIBLE|style,0,0,0,0,window,reinterpret_cast<HMENU>(static_cast<UINT_PTR>(id)),instance,nullptr);
        SendMessageW(h,WM_SETFONT,reinterpret_cast<WPARAM>(ui),TRUE);return h;
    }
    void button(UINT id,const wchar_t* title){buttons.push_back({id,control(L"BUTTON",title,WS_TABSTOP|BS_OWNERDRAW,id)});}
    HWND find(UINT id){for(auto [i,h]:buttons)if(i==id)return h;return nullptr;}
    void layout(){
        RECT r{};GetClientRect(window,&r);int w=r.right,h=r.bottom,x=12;
        MoveWindow(heading,12,8,std::max(0,w-24),28,TRUE);
        MoveWindow(mode,12,37,std::max(0,w-24),22,TRUE);
        for(UINT id:{BACK,FORWARD,RELOAD,HOME}){MoveWindow(find(id),x,65,66,30,TRUE);x+=70;}
        int aw=std::max(100,w-x-254);MoveWindow(address,x,65,aw,30,TRUE);x+=aw+4;
        for(UINT id:{GO,OPEN,SOURCE,INSPECT}){MoveWindow(find(id),x,65,59,30,TRUE);x+=62;}
        int top=find_open?143:103;
        int bottom=std::max(top+40,h-32),side=std::clamp(w/3,200,340);
        ShowWindow(find_input,find_open?SW_SHOW:SW_HIDE);
        MoveWindow(find_input,12,105,std::max(120,w-300),30,TRUE);
        int fx=w-282;for(UINT id:{FIND_PREV,FIND_NEXT,FIND_CLOSE}){ShowWindow(find(id),find_open?SW_SHOW:SW_HIDE);MoveWindow(find(id),fx,105,86,30,TRUE);fx+=90;}
        MoveWindow(body,12,top,std::max(0,w-side-30),bottom-top,TRUE);
        MoveWindow(find(OUTLINE),w-side-12,top,side/2-2,30,TRUE);
        MoveWindow(find(INDEX_PAGE),w-side/2-12,top,side/2,30,TRUE);
        MoveWindow(links,w-side-12,top+34,side,bottom-top-34,TRUE);
        MoveWindow(status,12,bottom+4,std::max(0,w-24),24,TRUE);
    }
    void update_buttons(){
        EnableWindow(find(BACK),!pending&&pos>0);
        EnableWindow(find(FORWARD),!pending&&pos+1<history.size());
        EnableWindow(find(RELOAD),!pending&&!page.url.empty()&&antariksa::safe_http(utf8(page.url)));
        EnableWindow(find(GO),!pending);EnableWindow(find(OPEN),!pending);
        EnableWindow(find(HOME),!pending);EnableWindow(find(SOURCE),!pending);EnableWindow(links,!pending);
    }
    void show(){
        auto title=display(page.doc.title);if(title.empty())title=L"Antarikṣa Lite";
        SetWindowTextW(window,(title+L" — Antarikṣa Lite").c_str());
        SetWindowTextW(heading,title.c_str());
        auto content=page.ok?(source?lines(page.body):lines(page.doc.text)):page.status;
        SetWindowTextW(body,content.c_str());SendMessageW(body,WM_SETFONT,reinterpret_cast<WPARAM>(source?mono:reading),TRUE);
        SetWindowTextW(find(SOURCE),source?L"Reader":L"Source");
        SendMessageW(links,LB_RESETCONTENT,0,0);destinations.clear();
        SetWindowTextW(find(OUTLINE),outline?L"Show links":L"Outline");
        if(outline){
            for(const auto& item:page.doc.headings){
                auto label=std::wstring((item.level-1)*2,L' ')+display(item.label);
                SendMessageW(links,LB_ADDSTRING,0,reinterpret_cast<LPARAM>(label.c_str()));
            }
        }else for(const auto& link:page.doc.links){
            auto url=resolve(page.url,link.target);if(url.empty())continue;
            destinations.push_back(url);auto label=display(link.label)+L"  —  "+url;
            SendMessageW(links,LB_ADDSTRING,0,reinterpret_cast<LPARAM>(label.c_str()));
        }
        SetWindowTextW(address,page.url.c_str());say(page.status);update_buttons();
    }
    void start(std::wstring url,bool add=true){
        if(pending)return;
        if(!antariksa::safe_http(utf8(url))){say(L"Enter an HTTP(S) address or a search query.");return;}
        if(add){
            if(!history.empty())history.resize(pos+1);
            history.push_back(url);if(history.size()>64)history.erase(history.begin());pos=history.size()-1;
        }
        SetWindowTextW(address,url.c_str());auto box=std::make_shared<Mailbox>();pending=box;
        try {std::thread([box,url=std::move(url)](){
            Result r;try{r=fetch(url);}catch(...){r.url=url;r.status=L"Unable to read document.";}
            std::lock_guard<std::mutex> guard(box->mutex);box->result=std::make_unique<Result>(std::move(r));
        }).detach();}catch(...){pending.reset();say(L"Unable to create network worker.");update_buttons();return;}
        say(L"Loading document…");update_buttons();
    }
    void start_search(){
        std::error_code ec;fs::create_directories(data,ec);if(ec){say(L"Could not create local index directory.");return;}
        auto db=data/L"search.sqlite";
        if(!fs::exists(db,ec))fs::copy_file(dir/L"starter.sqlite",db,fs::copy_options::skip_existing,ec);
        auto exe=dir/L"akshaya-search.exe";
        if(!fs::exists(exe,ec)){say(L"Akṣaya executable absent. Direct browsing remains available.");return;}
        job.reset(CreateJobObjectW(nullptr,nullptr));JOBOBJECT_EXTENDED_LIMIT_INFORMATION lim{};lim.BasicLimitInformation.LimitFlags=JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        if(!job||!SetInformationJobObject(job.value,JobObjectExtendedLimitInformation,&lim,sizeof(lim)))return;
        SECURITY_ATTRIBUTES sa{sizeof(sa),nullptr,TRUE};HANDLE a=nullptr,b=nullptr;
        if(!CreatePipe(&a,&b,&sa,4096))return;pipe.reset(a);Handle output(b);
        if(!SetHandleInformation(pipe.value,HANDLE_FLAG_INHERIT,0))return;
        Handle nul(CreateFileW(L"NUL",GENERIC_READ|GENERIC_WRITE,FILE_SHARE_READ|FILE_SHARE_WRITE,&sa,OPEN_EXISTING,0,nullptr));
        if(!nul)return;
        STARTUPINFOW si{};si.cb=sizeof(si);si.dwFlags=STARTF_USESTDHANDLES;si.hStdInput=nul.value;si.hStdOutput=output.value;si.hStdError=nul.value;
        auto cmd=quote(exe.wstring())+L" --db "+quote(db.wstring())+L" --memory ultra serve 127.0.0.1:0";
        PROCESS_INFORMATION pi{};
        if(!CreateProcessW(exe.c_str(),cmd.data(),nullptr,nullptr,TRUE,CREATE_NO_WINDOW|CREATE_SUSPENDED,nullptr,dir.c_str(),&si,&pi))return;
        Handle thread(pi.hThread);child.reset(pi.hProcess);
        if(!AssignProcessToJobObject(job.value,child.value)||ResumeThread(thread.value)==DWORD(-1)){TerminateProcess(child.value,1);child.reset();return;}
        started=GetTickCount64();say(L"Starting local Akṣaya index…");
    }
    void tick(){
        if(pending){
            std::unique_ptr<Result> result;
            {std::lock_guard<std::mutex> guard(pending->mutex);result=std::move(pending->result);}
            if(result){pending.reset();page=std::move(*result);source=false;show();}
        }
        if(child&&root.empty()){
            DWORD ready=0;char b[1024];DWORD n=0;
            if(PeekNamedPipe(pipe.value,nullptr,0,nullptr,&ready,nullptr)&&ready&&ReadFile(pipe.value,b,std::min<DWORD>(ready,sizeof(b)),&n,nullptr)){
                startup.append(b,n);if(startup.size()>8192)startup.erase(0,startup.size()-8192);
            }
            root=antariksa::local_endpoint(startup);
            if(!root.empty()){if(page.url.empty()&&!pending)say(L"Akṣaya ready. Enter a search query.");}
            else if(GetTickCount64()-started>15000){TerminateProcess(child.value,1);child.reset();pipe.reset();say(L"Akṣaya startup timed out.");}
        }
        if(child&&WaitForSingleObject(child.value,0)==WAIT_OBJECT_0){child.reset();pipe.reset();root.clear();say(L"Akṣaya stopped; direct browsing remains available.");}
    }
    void file(){
        wchar_t path[32768]={};OPENFILENAMEW f{};f.lStructSize=sizeof(f);f.hwndOwner=window;f.lpstrFile=path;f.nMaxFile=32768;
        f.lpstrFilter=L"HTML and text\0*.html;*.htm;*.txt\0";f.Flags=OFN_FILEMUSTEXIST|OFN_NOCHANGEDIR;
        if(!GetOpenFileNameW(&f))return;
        std::ifstream in(fs::path(path),std::ios::binary);if(!in){say(L"Unable to read local file.");return;}
        Result r;r.body.resize(R::body_limit);in.read(r.body.data(),static_cast<std::streamsize>(r.body.size()));r.body.resize(static_cast<size_t>(in.gcount()));
        r.ok=true;r.url=path;
        if(R::lower(fs::path(path).extension().string())==".txt"){r.doc.title="Text document";r.doc.text=r.body.substr(0,R::text_limit);r.doc.truncated=r.body.size()>R::text_limit;}
        else r.doc=R::parse(r.body);
        r.doc.truncated|=r.body.size()==R::body_limit;r.status=L"Local document — "+std::to_wstring(r.body.size())+L" bytes"+(r.doc.truncated?L" (limited)":L"");
        page=std::move(r);source=false;history.clear();pos=0;show();
    }
    void find_text(bool backward){
        if(!find_open){find_open=true;layout();SetFocus(find_input);return;}
        auto needle=text(find_input);if(needle.empty())return;
        auto content=text(body);DWORD a=0,b=0;
        SendMessageW(body,EM_GETSEL,reinterpret_cast<WPARAM>(&a),reinterpret_cast<LPARAM>(&b));
        auto hit=antariksa::find_wrap(content,needle,backward?a:b,backward);
        if(hit==std::wstring::npos){say(L"No matching text.");return;}
        SetFocus(body);SendMessageW(body,EM_SETSEL,hit,hit+needle.size());SendMessageW(body,EM_SCROLLCARET,0,0);
        say(L"Match found (wrap enabled).");
    }
    void command(UINT id){
        if(id==FIND_OPEN){find_open=true;layout();SetFocus(find_input);SendMessageW(find_input,EM_SETSEL,0,-1);return;}
        if(id==FIND_CLOSE){find_open=false;layout();SetFocus(body);return;}
        if(id==FIND_NEXT||id==FIND_PREV){find_text(id==FIND_PREV);return;}
        if(id==OUTLINE&&!pending){outline=!outline;if(outline)source=false;show();return;}
        if(id==INDEX_PAGE&&!pending){if(!root.empty())start(wide(root+"/index"));else say(L"Local search is not ready.");return;}
        if(id==FOCUS){SetFocus(address);SendMessageW(address,EM_SETSEL,0,-1);return;}
        if(id==SOURCE&&!pending){source=!source;if(source)outline=false;show();return;}
        if(id==INSPECT){
            auto info=L"Engine: native C++ text renderer / WinHTTP\r\nURL: "+page.url+L"\r\nStatus: "+page.status+L"\r\nParsed links: "+std::to_wstring(page.doc.links.size())+L"\r\nScripts: disabled (no JavaScript engine)\r\nCSS: not implemented";
            MessageBoxW(window,info.c_str(),L"Document inspector",MB_OK|MB_ICONINFORMATION);return;
        }
        if(pending)return;
        if(id==GO){auto url=antariksa::address(utf8(text(address)),root);if(url.empty())say(L"Search not ready or unsupported URL.");else start(wide(url));}
        else if(id==HOME){if(!root.empty())start(wide(root+"/"));else say(L"Local search is not ready.");}
        else if(id==BACK&&pos>0){--pos;start(history[pos],false);}
        else if(id==FORWARD&&pos+1<history.size()){++pos;start(history[pos],false);}
        else if(id==RELOAD&&!page.url.empty())start(page.url,false);
        else if(id==OPEN)file();
        else if(id==LINKS){auto selected=SendMessageW(links,LB_GETCURSEL,0,0);if(selected>=0&&outline&&static_cast<size_t>(selected)<page.doc.headings.size()){
            const auto& item=page.doc.headings[static_cast<size_t>(selected)];auto at=lines(std::string_view(page.doc.text).substr(0,item.offset)).size();
            SetFocus(body);SendMessageW(body,EM_SETSEL,at,at);SendMessageW(body,EM_SCROLLCARET,0,0);
        }else if(selected>=0&&!outline&&static_cast<size_t>(selected)<destinations.size())start(destinations[static_cast<size_t>(selected)]);}
    }
    bool init(){
        ui=CreateFontW(-16,0,0,0,FW_NORMAL,FALSE,FALSE,FALSE,DEFAULT_CHARSET,0,0,0,0,L"Segoe UI");
        reading=CreateFontW(-19,0,0,0,FW_NORMAL,FALSE,FALSE,FALSE,DEFAULT_CHARSET,0,0,0,0,L"Segoe UI");
        mono=CreateFontW(-16,0,0,0,FW_NORMAL,FALSE,FALSE,FALSE,DEFAULT_CHARSET,0,0,0,0,L"Consolas");
        heading=control(L"STATIC",L"Antarikṣa Lite",SS_LEFTNOWORDWRAP,0);SendMessageW(heading,WM_SETFONT,reinterpret_cast<WPARAM>(reading),TRUE);
        mode=control(L"STATIC",L"Independent reader  •  Double-click a link to navigate  •  No scripts, images or CSS",SS_LEFTNOWORDWRAP,0);
        for(auto item:std::initializer_list<std::pair<UINT,const wchar_t*>>{{BACK,L"Back"},{FORWARD,L"Forward"},{RELOAD,L"Reload"},{HOME,L"Search"},{GO,L"Go"},{OPEN,L"Open"},{SOURCE,L"Source"},{INSPECT,L"Info"},{FIND_PREV,L"Previous"},{FIND_NEXT,L"Next"},{FIND_CLOSE,L"Close"},{OUTLINE,L"Outline"},{INDEX_PAGE,L"Index"}})button(item.first,item.second);
        address=control(L"EDIT",L"",WS_TABSTOP|ES_AUTOHSCROLL,ADDRESS,WS_EX_CLIENTEDGE);
        SendMessageW(address,EM_SETLIMITTEXT,4096,0);SendMessageW(address,EM_SETCUEBANNER,TRUE,reinterpret_cast<LPARAM>(L"Search Akṣaya or enter an address"));
        find_input=control(L"EDIT",L"",WS_TABSTOP|ES_AUTOHSCROLL,0,WS_EX_CLIENTEDGE);
        SendMessageW(find_input,EM_SETLIMITTEXT,256,0);SendMessageW(find_input,EM_SETCUEBANNER,TRUE,reinterpret_cast<LPARAM>(L"Find in document"));
        body=control(L"EDIT",L"Enter a web address, search Akṣaya, or open an HTML file. This lightweight reader does not run web scripts.",WS_TABSTOP|WS_VSCROLL|ES_MULTILINE|ES_AUTOVSCROLL|ES_READONLY,BODY,WS_EX_CLIENTEDGE);
        SendMessageW(body,WM_SETFONT,reinterpret_cast<WPARAM>(reading),TRUE);SendMessageW(body,EM_SETLIMITTEXT,R::body_limit*2,0);
        links=control(L"LISTBOX",L"",WS_TABSTOP|WS_VSCROLL|LBS_NOTIFY|LBS_NOINTEGRALHEIGHT,LINKS,WS_EX_CLIENTEDGE);
        status=control(L"STATIC",L"Ready",SS_LEFTNOWORDWRAP,STATUS);
        wchar_t exe[32768]={};if(!GetModuleFileNameW(nullptr,exe,32768))return false;dir=fs::path(exe).parent_path();
        PWSTR local=nullptr;if(FAILED(SHGetKnownFolderPath(FOLDERID_LocalAppData,0,nullptr,&local)))return false;
        data=fs::path(local)/L"AntariksaLite";CoTaskMemFree(local);
        layout();update_buttons();SetTimer(window,TICK,100,nullptr);start_search();return true;
    }
    ~Lite(){job.reset();if(ui)DeleteObject(ui);if(reading)DeleteObject(reading);if(mono)DeleteObject(mono);}
};
Lite app;
LRESULT CALLBACK proc(HWND h,UINT m,WPARAM w,LPARAM l){
    switch(m){
        case WM_CREATE:app.window=h;return app.init()?0:-1;
        case WM_SIZE:if(app.address)app.layout();return 0;
        case WM_DRAWITEM:if(antariksa::chrome::draw(*reinterpret_cast<DRAWITEMSTRUCT*>(l),w==GO))return TRUE;break;
        case WM_GETMINMAXINFO:reinterpret_cast<MINMAXINFO*>(l)->ptMinTrackSize={850,460};return 0;
        case WM_COMMAND:if(LOWORD(w)!=LINKS||HIWORD(w)==LBN_DBLCLK)app.command(LOWORD(w));return 0;
        case WM_TIMER:if(w==TICK)app.tick();return 0;
        case WM_DESTROY:KillTimer(h,TICK);PostQuitMessage(0);return 0;
    }return DefWindowProcW(h,m,w,l);
}
int WINAPI wWinMain(HINSTANCE instance,HINSTANCE,PWSTR cmd,int show){
    if(cmd&&std::wstring(cmd)==L"--self-test"){auto d=R::parse("<title>Test</title><p>Native HTML</p>");return d.title=="Test"&&d.text=="Native HTML\n"?0:1;}
    if(cmd&&std::wstring(cmd).rfind(L"--test-url ",0)==0){auto url=std::wstring(cmd).substr(11);auto r=fetch(url);return r.ok&&r.code==200&&!r.doc.text.empty()&&r.body.size()>0?0:1;}
    if(FAILED(CoInitializeEx(nullptr,COINIT_APARTMENTTHREADED)))return 1;
    Handle single(CreateMutexW(nullptr,FALSE,L"Local\\AntariksaLitePreview"));
    if(!single||GetLastError()==ERROR_ALREADY_EXISTS){CoUninitialize();return 1;}
    INITCOMMONCONTROLSEX cc{sizeof(cc),ICC_STANDARD_CLASSES};InitCommonControlsEx(&cc);app.instance=instance;
    WNDCLASSW wc{};wc.lpfnWndProc=proc;wc.hInstance=instance;wc.lpszClassName=L"AntariksaLite";wc.hCursor=LoadCursorW(nullptr,IDC_ARROW);wc.hbrBackground=reinterpret_cast<HBRUSH>(COLOR_WINDOW+1);
    RegisterClassW(&wc);
    HWND h=CreateWindowExW(0,wc.lpszClassName,L"Antarikṣa Lite",WS_OVERLAPPEDWINDOW,CW_USEDEFAULT,CW_USEDEFAULT,1120,760,nullptr,nullptr,instance,nullptr);
    if(!h){CoUninitialize();return 1;}
    ACCEL keys[]={{FVIRTKEY|FCONTROL,'F',FIND_OPEN},{FVIRTKEY,VK_F3,FIND_NEXT},{FVIRTKEY|FSHIFT,VK_F3,FIND_PREV},{FVIRTKEY|FCONTROL,'L',FOCUS},{FVIRTKEY|FCONTROL,'O',OPEN},{FVIRTKEY,VK_F5,RELOAD},{FVIRTKEY|FALT,VK_LEFT,BACK},{FVIRTKEY|FALT,VK_RIGHT,FORWARD}};
    HACCEL acc=CreateAcceleratorTableW(keys,static_cast<int>(sizeof(keys)/sizeof(keys[0])));ShowWindow(h,show);MSG msg{};int code;
    while((code=GetMessageW(&msg,nullptr,0,0))>0){
        if(msg.message==WM_KEYDOWN&&msg.wParam==VK_RETURN&&msg.hwnd==app.find_input){app.command((GetKeyState(VK_SHIFT)&0x8000)?FIND_PREV:FIND_NEXT);continue;}
        if(msg.message==WM_KEYDOWN&&msg.wParam==VK_ESCAPE&&app.find_open){app.command(FIND_CLOSE);continue;}
        if(msg.message==WM_KEYDOWN&&msg.wParam==VK_RETURN&&msg.hwnd==app.address){app.command(GO);continue;}
        if(msg.message==WM_KEYDOWN&&msg.wParam==VK_RETURN&&msg.hwnd==app.links){app.command(LINKS);continue;}
        if(!TranslateAcceleratorW(h,acc,&msg)){TranslateMessage(&msg);DispatchMessageW(&msg);}
    }
    DestroyAcceleratorTable(acc);CoUninitialize();return code<0?1:static_cast<int>(msg.wParam);
}
