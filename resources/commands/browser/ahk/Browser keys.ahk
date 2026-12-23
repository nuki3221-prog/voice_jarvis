#NoEnv
#NoTrayIcon
#SingleInstance Force
SetWorkingDir %A_ScriptDir%

; presses the keys in the browser, even if another window is active
keys = %1%

for i, exe in ["chrome.exe", "msedge.exe", "firefox.exe", "opera.exe", "brave.exe", "vivaldi.exe"]
    GroupAdd, browsers, ahk_exe %exe%

IfWinNotActive, ahk_group browsers
{
    ; the last used one
    WinActivate, ahk_group browsers
    WinWaitActive, ahk_group browsers,, 2
    if (ErrorLevel)
        ExitApp
}
Send, %keys%
