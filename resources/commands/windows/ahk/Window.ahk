#NoEnv
#NoTrayIcon
#SingleInstance Force
SetWorkingDir %A_ScriptDir%

; argument: close, minimize, maximize, restore, next
action = %1%

if (action = "next")
{
    Send, !{Tab}
    ExitApp
}

; never touch the desktop and the taskbar
WinGetClass, class, A
if class in Progman,WorkerW,Shell_TrayWnd
    ExitApp

if (action = "close")
    WinClose, A
else if (action = "minimize")
    WinMinimize, A
else if (action = "maximize")
    WinMaximize, A
else if (action = "restore")
    WinRestore, A
