#NoEnv
#NoTrayIcon
#SingleInstance Force
SetWorkingDir %A_ScriptDir%

; steam://exit would start Steam if it is not running
Process, Exist, steam.exe
if (ErrorLevel)
    Run, steam://exit
