#NoEnv
#NoTrayIcon
#SingleInstance Force
SetWorkingDir %A_ScriptDir%

for i, exe in ["chrome.exe", "msedge.exe", "firefox.exe", "browser.exe", "opera.exe", "brave.exe", "vivaldi.exe"]
    GroupAdd, browsers, ahk_exe %exe%

WinClose, ahk_group browsers
