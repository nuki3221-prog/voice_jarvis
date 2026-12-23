#NoEnv
#NoTrayIcon
#SingleInstance Force
SetWorkingDir %A_ScriptDir%

; only the folder windows: explorer.exe itself is also the desktop and the taskbar
GroupAdd, folders, ahk_class CabinetWClass
WinClose, ahk_group folders
