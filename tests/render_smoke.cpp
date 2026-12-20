// Real WebView2 rendering smoke test on a Windows runner with installed runtime.
#include <windows.h>
#include <wrl.h>
#include <WebView2.h>
#include <filesystem>
#include <string>
using Microsoft::WRL::ComPtr;
using Microsoft::WRL::Callback;
namespace fs=std::filesystem;
namespace {
ComPtr<ICoreWebView2Environment> env;
ComPtr<ICoreWebView2Controller> controller;
ComPtr<ICoreWebView2> view;
int result=2;
bool done=false;
void finish(int code){if(!done){done=true;result=code;PostQuitMessage(code);}}
LRESULT CALLBACK window_proc(HWND h,UINT m,WPARAM w,LPARAM l){
    if(m==WM_TIMER){finish(2);return 0;}
    return DefWindowProcW(h,m,w,l);
}
}
int WINAPI wWinMain(HINSTANCE instance,HINSTANCE,PWSTR,int){
    LPWSTR version=nullptr;
    if(FAILED(GetAvailableCoreWebView2BrowserVersionString(nullptr,&version))||!version)return 3;
    CoTaskMemFree(version);
    if(FAILED(CoInitializeEx(nullptr,COINIT_APARTMENTTHREADED)))return 2;
    WNDCLASSW wc{};wc.lpfnWndProc=window_proc;wc.hInstance=instance;wc.lpszClassName=L"AntariksaRenderSmoke";
    RegisterClassW(&wc);
    HWND host=CreateWindowExW(0,wc.lpszClassName,L"Render smoke test",WS_OVERLAPPEDWINDOW,
        CW_USEDEFAULT,CW_USEDEFAULT,600,400,nullptr,nullptr,instance,nullptr);
    if(!host){CoUninitialize();return 2;}
    auto path=fs::temp_directory_path()/(L"antariksa-smoke-"+std::to_wstring(GetCurrentProcessId()));
    std::error_code ec;fs::create_directories(path,ec);
    if(ec){DestroyWindow(host);CoUninitialize();return 2;}
    SetTimer(host,1,30000,nullptr);
    HRESULT hr=CreateCoreWebView2EnvironmentWithOptions(nullptr,path.c_str(),nullptr,
        Callback<ICoreWebView2CreateCoreWebView2EnvironmentCompletedHandler>(
            [host](HRESULT status,ICoreWebView2Environment* e)->HRESULT{
                if(FAILED(status)||!e){finish(2);return S_OK;}
                env=e;
                HRESULT setup=env->CreateCoreWebView2Controller(host,
                    Callback<ICoreWebView2CreateCoreWebView2ControllerCompletedHandler>(
                        [](HRESULT status,ICoreWebView2Controller* c)->HRESULT{
                            if(FAILED(status)||!c){finish(2);return S_OK;}
                            controller=c;controller->get_CoreWebView2(&view);
                            if(!view){finish(2);return S_OK;}
                            RECT bounds{0,0,500,300};controller->put_Bounds(bounds);
                            EventRegistrationToken token{};
                            HRESULT sub=view->add_NavigationCompleted(
                                Callback<ICoreWebView2NavigationCompletedEventHandler>(
                                    [](ICoreWebView2* sender,ICoreWebView2NavigationCompletedEventArgs* a)->HRESULT{
                                        BOOL ok=FALSE;a->get_IsSuccess(&ok);if(!ok){finish(2);return S_OK;}
                                        HRESULT script=sender->ExecuteScript(
                                            L"document.getElementById('box').textContent==='script passed' && getComputedStyle(document.getElementById('box')).display==='grid' && document.querySelector('svg circle')!==null",
                                            Callback<ICoreWebView2ExecuteScriptCompletedHandler>(
                                                [](HRESULT status,LPCWSTR json)->HRESULT{
                                                    if(FAILED(status)||!json||std::wstring(json)!=L"true"){finish(2);return S_OK;}
                                                    HRESULT cdp=view->CallDevToolsProtocolMethod(L"Runtime.evaluate",
                                                        LR"({"expression":"6*7","returnByValue":true})",
                                                        Callback<ICoreWebView2CallDevToolsProtocolMethodCompletedHandler>(
                                                            [](HRESULT result,LPCWSTR response)->HRESULT{
                                                                finish(SUCCEEDED(result)&&response&&std::wstring(response).find(L"\"value\":42")!=std::wstring::npos?0:2);
                                                                return S_OK;
                                                            }).Get());
                                                    if(FAILED(cdp))finish(2);
                                                    return S_OK;
                                                }).Get());
                                        if(FAILED(script))finish(2);
                                        return S_OK;
                                    }).Get(),&token);
                            if(FAILED(sub)){finish(2);return S_OK;}
                            HRESULT nav=view->NavigateToString(
                                L"<!doctype html><html><head><style>#box{display:grid}</style></head><body>"
                                L"<div id='box'>pending</div><svg><circle r='1'/></svg>"
                                L"<script>document.getElementById('box').textContent='script passed';</script></body></html>");
                            if(FAILED(nav))finish(2);
                            return S_OK;
                        }).Get());
                if(FAILED(setup))finish(2);
                return S_OK;
            }).Get());
    if(FAILED(hr))finish(2);
    MSG msg{};while(GetMessageW(&msg,nullptr,0,0)>0){TranslateMessage(&msg);DispatchMessageW(&msg);}
    KillTimer(host,1);if(controller)controller->Close();view.Reset();controller.Reset();env.Reset();
    DestroyWindow(host);CoUninitialize();fs::remove_all(path,ec);
    return result;
}
