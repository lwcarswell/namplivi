#include "host_focus.h"
#include <juce_audio_processors/juce_audio_processors.h>

#ifdef _WIN32
#include <string_view>
#include <windows.h>
#endif

namespace npl {

#ifdef _WIN32
namespace {
// Reaper's FX chain window holds the list of the track's plugins as the dialog item 1076, a
// SysListView32, beside the window that holds the plugin's own. Docked, the chain is deeper in
// Reaper's main window: the list is looked for under each ancestor in turn.
constexpr int ReaperPluginList=1076;

HWND reaperPluginList(HWND window) {
    for(HWND above=GetParent(window);above!=nullptr;above=GetParent(above)) {
        HWND list=GetDlgItem(above,ReaperPluginList);
        wchar_t kind[32]{};
        if(list!=nullptr && GetClassNameW(list,kind,32)>0 && std::wstring_view(kind)==L"SysListView32"
           && IsWindowVisible(list))
            return list;
    }
    return nullptr;
}
}

bool focusTheHostsPluginList(void* window) {
    if(window==nullptr || !juce::PluginHostType().isReaper())return false;
    HWND list=reaperPluginList(static_cast<HWND>(window));
    if(list==nullptr)return false;
    SetFocus(list);
    return GetFocus()==list;
}
#else
bool focusTheHostsPluginList(void*) { return false; }
#endif

}
