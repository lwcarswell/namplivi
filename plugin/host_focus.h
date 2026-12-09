#pragma once
// What the plugin's window knows of its host's own windows. Everything that depends on Windows or
// on one host stays here.

namespace npl {

// Gives the keyboard focus to the host's list of the track's plugins, the one the host's own F6
// came from, when the host is Reaper and that list is found above `window`, the plugin window's
// native handle. False otherwise: the focus stays where it is.
bool focusTheHostsPluginList(void* window);

}
