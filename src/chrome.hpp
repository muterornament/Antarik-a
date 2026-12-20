#pragma once
#include <windows.h>
#include <commctrl.h>
#include <string>

namespace antariksa::chrome {
inline bool high_contrast(){
    HIGHCONTRASTW hc{};hc.cbSize=sizeof(hc);
    return SystemParametersInfoW(SPI_GETHIGHCONTRAST,sizeof(hc),&hc,0)&&(hc.dwFlags&HCF_HIGHCONTRASTON);
}
inline bool draw(const DRAWITEMSTRUCT& d,bool primary=false){
    if(d.CtlType!=ODT_BUTTON&&d.CtlType!=ODT_TAB)return false;
    bool hc=high_contrast(),selected=(d.itemState&ODS_SELECTED)!=0,disabled=(d.itemState&ODS_DISABLED)!=0;
    const COLORREF surface=hc?GetSysColor(COLOR_BTNFACE):RGB(243,246,249);
    const COLORREF accent=hc?GetSysColor(COLOR_HIGHLIGHT):RGB(28,75,96);
    const COLORREF foreground=hc?GetSysColor(COLOR_BTNTEXT):RGB(30,43,55);
    const COLORREF fill=disabled?surface:(primary||selected)?accent:RGB(255,255,255);
    const COLORREF ink=disabled?GetSysColor(COLOR_GRAYTEXT):(primary||selected)?(hc?GetSysColor(COLOR_HIGHLIGHTTEXT):RGB(255,255,255)):foreground;
    RECT r=d.rcItem;auto back=CreateSolidBrush(surface);FillRect(d.hDC,&r,back);DeleteObject(back);
    auto brush=CreateSolidBrush(hc&&!(primary||selected)?surface:fill);
    auto pen=CreatePen(PS_SOLID,1,hc?GetSysColor(COLOR_BTNTEXT):(primary||selected)?accent:RGB(206,216,225));
    auto old_brush=SelectObject(d.hDC,brush),old_pen=SelectObject(d.hDC,pen);
    InflateRect(&r,-1,-1);RoundRect(d.hDC,r.left,r.top,r.right,r.bottom,10,10);
    SelectObject(d.hDC,old_brush);SelectObject(d.hDC,old_pen);DeleteObject(brush);DeleteObject(pen);
    wchar_t value[256]={};
    if(d.CtlType==ODT_TAB){TCITEMW item{};item.mask=TCIF_TEXT;item.pszText=value;item.cchTextMax=256;TabCtrl_GetItem(d.hwndItem,static_cast<int>(d.itemID),&item);}
    else GetWindowTextW(d.hwndItem,value,256);
    auto font=reinterpret_cast<HFONT>(SendMessageW(d.hwndItem,WM_GETFONT,0,0));auto old_font=font?SelectObject(d.hDC,font):nullptr;
    SetTextColor(d.hDC,ink);SetBkMode(d.hDC,TRANSPARENT);InflateRect(&r,-5,-2);
    DrawTextW(d.hDC,value,-1,&r,DT_SINGLELINE|DT_CENTER|DT_VCENTER|DT_END_ELLIPSIS|DT_NOPREFIX);
    if(old_font)SelectObject(d.hDC,old_font);
    if(d.itemState&ODS_FOCUS)DrawFocusRect(d.hDC,&r);
    return true;
}
}
