param(
    [Parameter(Mandatory)][int]$EditorProcess,
    [Parameter(Mandatory)][int]$ListHandle
)
$ErrorActionPreference='Stop'
Add-Type -AssemblyName UIAutomationClient,UIAutomationTypes,WindowsBase
$proc=Get-Process -Id $EditorProcess
if($proc.ProcessName -ne 'CreationKit'){throw 'Expected CreationKit'}
$el=[System.Windows.Automation.AutomationElement]::FromHandle([IntPtr]$ListHandle)
if($el.Current.ProcessId -ne $EditorProcess -or $el.Current.ClassName -ne 'SysListView32'){
    throw 'Expected an editor list'
}
Add-Type -ReferencedAssemblies Accessibility -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
using Accessibility;
public class AccessibleTable{
 [DllImport("oleacc.dll")] static extern int AccessibleObjectFromWindow(IntPtr hwnd,uint objectId,ref Guid iid,[MarshalAs(UnmanagedType.Interface)] out object accessible);
 [DllImport("oleacc.dll")] static extern int AccessibleChildren(IAccessible p, int i,int n,[Out,MarshalAs(UnmanagedType.LPArray,SizeParamIndex=2)] object[] r,out int read);
 public static IAccessible Get(int h){
  object a; Guid iid=typeof(IAccessible).GUID;
  Marshal.ThrowExceptionForHR(AccessibleObjectFromWindow((IntPtr)h,0xfffffffc,ref iid,out a));
  return (IAccessible)a;
 }
 public static string[] Rows(int h,int max){
  var a=Get(h);int count=Math.Min(max,a.accChildCount);object[] rows=new object[count];int read;
  Marshal.ThrowExceptionForHR(AccessibleChildren(a,0,count,rows,out read));var data=new string[read];
  for(int i=0;i<read;i++){
   var child=rows[i] as IAccessible;
   var sel=child==null?rows[i]:0;
   var el=child??a;
   int x,y,w,d;el.accLocation(out x,out y,out w,out d,sel);
   data[i]=String.Format("{0} {1} {2},{3},{4},{5} {6} | {7} | {8}",i,sel,x,y,w,d,el.get_accName(sel),el.get_accValue(sel),el.get_accDescription(sel));
  }
  return data;
 }
}
"@
[AccessibleTable]::Rows($ListHandle,3500)
