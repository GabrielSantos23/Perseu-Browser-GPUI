# Makes perseus.exe: CEF's bootstrap, which starts Chromium's sandbox and then loads the perseus.dll beside it
# (shell/src/lib.rs RunWinMain), with Perseus' icon in place of CEF's and without CEF's version text, which Task
# Manager would show as the program's name.
#   scripts/make-exe.ps1 -Bootstrap <CEF>/bootstrap.exe -Icon shell/assets/perseus.ico -Out <folder>/perseus.exe
param([Parameter(Mandatory)] $Bootstrap, [Parameter(Mandatory)] $Icon, [Parameter(Mandatory)] $Out)
$ErrorActionPreference = 'Stop'
Add-Type -TypeDefinition @'
using System; using System.Collections.Generic; using System.ComponentModel; using System.Runtime.InteropServices;
public static class ExeResources {
  delegate bool NameProc(IntPtr module, IntPtr type, IntPtr name, IntPtr param);
  delegate bool LangProc(IntPtr module, IntPtr type, IntPtr name, ushort lang, IntPtr param);
  const string K = "kernel32.dll";
  [DllImport(K, SetLastError = true, CharSet = CharSet.Unicode)] static extern IntPtr LoadLibraryEx(string file, IntPtr zero, uint flags);
  [DllImport(K)] static extern bool FreeLibrary(IntPtr module);
  [DllImport(K, CharSet = CharSet.Unicode)] static extern bool EnumResourceNames(IntPtr module, IntPtr type, NameProc proc, IntPtr param);
  [DllImport(K, CharSet = CharSet.Unicode)] static extern bool EnumResourceLanguages(IntPtr module, IntPtr type, IntPtr name, LangProc proc, IntPtr param);
  [DllImport(K, SetLastError = true, CharSet = CharSet.Unicode)] static extern IntPtr BeginUpdateResource(string file, bool clear);
  [DllImport(K, SetLastError = true, CharSet = CharSet.Unicode)] static extern bool UpdateResource(IntPtr update, IntPtr type, IntPtr name, ushort lang, byte[] data, int size);
  [DllImport(K, SetLastError = true, CharSet = CharSet.Unicode)] static extern bool EndUpdateResource(IntPtr update, bool discard);
  static void Check(bool ok) { if (!ok) throw new Win32Exception(); }
  public static void Set(string exe, byte[] ico) {
    IntPtr ICON = (IntPtr)3, GROUP = (IntPtr)14, VERSION = (IntPtr)16;
    var old = new List<Tuple<IntPtr, IntPtr, ushort>>(); var names = new List<IntPtr>();
    IntPtr module = LoadLibraryEx(exe, IntPtr.Zero, 2); Check(module != IntPtr.Zero);
    foreach (IntPtr type in new[] { ICON, GROUP, VERSION })
      EnumResourceNames(module, type, (m, t, n, p) => {
        // A name rather than a number is a string in the module: it's copied, as the module goes before the update.
        IntPtr name = ((ulong)n.ToInt64() >> 16) == 0 ? n : Marshal.StringToHGlobalUni(Marshal.PtrToStringUni(n));
        EnumResourceLanguages(m, t, n, (m2, t2, n2, lang, p2) => { old.Add(Tuple.Create(t, name, lang)); return true; }, IntPtr.Zero);
        return true;
      }, IntPtr.Zero);
    FreeLibrary(module);
    IntPtr update = BeginUpdateResource(exe, false); Check(update != IntPtr.Zero);
    foreach (var o in old) Check(UpdateResource(update, o.Item1, o.Item2, o.Item3, null, 0));
    // An .ico's directory has each picture's offset in its last 4 bytes; a resource's has its id, in 2.
    int count = BitConverter.ToUInt16(ico, 4); var group = new List<byte>(new ArraySegment<byte>(ico, 0, 6));
    for (int i = 0; i < count; i++) {
      int at = 6 + 16 * i, size = BitConverter.ToInt32(ico, at + 8); var picture = new byte[size];
      Array.Copy(ico, BitConverter.ToInt32(ico, at + 12), picture, 0, size);
      Check(UpdateResource(update, ICON, (IntPtr)(i + 1), 1033, picture, size));
      group.AddRange(new ArraySegment<byte>(ico, at, 12)); group.AddRange(BitConverter.GetBytes((ushort)(i + 1)));
    }
    Check(UpdateResource(update, GROUP, (IntPtr)1, 1033, group.ToArray(), group.Count));
    Check(EndUpdateResource(update, false));
  }
}
'@
Copy-Item $Bootstrap $Out -Force
[ExeResources]::Set((Resolve-Path $Out).ProviderPath, [IO.File]::ReadAllBytes((Resolve-Path $Icon).ProviderPath))
