#NoEnv
#NoTrayIcon
#SingleInstance Force
SetWorkingDir %A_ScriptDir%

; opens a program, a folder or a site with the default application
target = %1%
Run, %target%
