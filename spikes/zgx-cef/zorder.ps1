# Lists the spike's windows from the top of the z-order down (ZgxPopup = the menu), with visibility and owner.
# Run it while the menu is "open" (menu open: true) but not showing.
$s = @'
using System; using System.Runtime.InteropServices; using System.Text;
public class ZOrder {
 [StructLayout(LayoutKind.Sequential)] public struct R { public int L,T,Rt,B; }
 [DllImport("user32.dll")] static extern IntPtr GetWindow(IntPtr h, uint c);
 [DllImport("user32.dll")] static extern IntPtr GetTopWindow(IntPtr h);
 [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
 [DllImport("user32.dll")] static extern bool IsWindowEnabled(IntPtr h);
 [DllImport("user32.dll")] static extern int GetClassName(IntPtr h, StringBuilder s, int n);
 [DllImport("user32.dll")] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
 [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint p);
 [DllImport("user32.dll")] static extern IntPtr GetWindowLongPtr(IntPtr h, int i);
 [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out R r);
 [DllImport("dwmapi.dll")] static extern int DwmGetWindowAttribute(IntPtr h, int a, out int v, int s);
 public static string Dump(uint pid){
  var sb=new StringBuilder(); int i=0;
  for(var h=GetTopWindow(IntPtr.Zero); h!=IntPtr.Zero; h=GetWindow(h,2), i++){
   uint p, t = GetWindowThreadProcessId(h,out p); if(p!=pid) continue;
   var c=new StringBuilder(128); GetClassName(h,c,128); var n=new StringBuilder(128); GetWindowText(h,n,128);
   R r; GetWindowRect(h,out r); int cloaked; DwmGetWindowAttribute(h,14,out cloaked,4);
   long ex=GetWindowLongPtr(h,-20).ToInt64();
   sb.AppendFormat("#{0} {1} '{2}' hwnd={3} thread={4} vis={5} enabled={6} cloaked={7} owner={8} ex={9:X} rect={10},{11},{12},{13}\n",
     i, c, n, h, t, IsWindowVisible(h), IsWindowEnabled(h), cloaked, GetWindow(h,4), ex, r.L, r.T, r.Rt, r.B);
  }
  return sb.ToString();
 }
}
'@
Add-Type $s
foreach ($p in Get-Process zgx-cef-spike) { "== pid $($p.Id)"; [ZOrder]::Dump([uint32]$p.Id) }
