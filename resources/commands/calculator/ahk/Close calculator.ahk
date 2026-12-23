#NoEnv
#NoTrayIcon
#SingleInstance Force
SetWorkingDir %A_ScriptDir%

; Windows 11, Windows 10 and the classic one
for i, name in ["CalculatorApp.exe", "Calculator.exe", "calc.exe"]
    Process, Close, %name%
