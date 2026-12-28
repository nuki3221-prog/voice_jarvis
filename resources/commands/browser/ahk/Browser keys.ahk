#NoEnv
#NoTrayIcon
#SingleInstance Force
SetWorkingDir %A_ScriptDir%

#Include %A_ScriptDir%\..\..\apps\ahk\_apps.ahk

; presses the keys in the browser, even if another window is active
; exit code 1: there is no browser
keys = %1%
if (DryRun("browser " keys))
    ExitApp

for i, exe in ["chrome.exe", "msedge.exe", "firefox.exe", "opera.exe", "brave.exe", "vivaldi.exe"]
    GroupAdd, browsers, ahk_exe %exe%

IfWinNotActive, ahk_group browsers
{
    ; the last used one
    IfWinNotExist, ahk_group browsers
        ExitApp, 1
    WinActivate, ahk_group browsers
    WinWaitActive, ahk_group browsers,, 2
    if (ErrorLevel)
        ExitApp, 1
}
Send, %keys%
ExitApp
