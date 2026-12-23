#NoEnv
#NoTrayIcon
#SingleInstance Force
SetWorkingDir %A_ScriptDir%

; first argument: 0 - sleep, 1 - hibernate
DllCall("PowrProf\SetSuspendState", "int", 0, "int", 0, "int", 0)
