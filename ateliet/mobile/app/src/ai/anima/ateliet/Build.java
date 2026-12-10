package ai.anima.ateliet;

import android.content.Context;
import android.content.pm.PackageInfo;

/** A versão vem do próprio APK (aapt2 --version-code), nunca de uma constante. */
public final class Build {

    public static int versionCode(Context c) {
        try {
            PackageInfo i = c.getPackageManager().getPackageInfo(c.getPackageName(), 0);
            return (int) i.getLongVersionCode();
        } catch (Exception e) {
            return 0;
        }
    }

    public static String versionName(Context c) {
        try {
            PackageInfo i = c.getPackageManager().getPackageInfo(c.getPackageName(), 0);
            return i.versionName == null ? "?" : i.versionName;
        } catch (Exception e) {
            return "?";
        }
    }
}
