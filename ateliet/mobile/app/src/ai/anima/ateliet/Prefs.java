package ai.anima.ateliet;

import android.content.Context;
import android.content.SharedPreferences;

/** Preferências do app: o endereço do Mac, o token e o tema. */
public final class Prefs {

    private final Context ctx;
    private final SharedPreferences sp;

    public Prefs(Context c) {
        ctx = c.getApplicationContext();
        sp = c.getSharedPreferences("ateliet", Context.MODE_PRIVATE);
    }

    public String host() { return sp.getString("host", ""); }
    public int port() { return sp.getInt("port", 7788); }
    public String token() { return sp.getString("token", ""); }
    public String theme() { return sp.getString("theme", "light"); }
    public String vaultName() { return sp.getString("vault_name", "vault"); }
    public long lastSync() { return sp.getLong("last_sync", 0); }
    public String lastSyncSummary() { return sp.getString("last_sync_summary", ""); }

    public void save(String host, int port, String token, String theme) {
        sp.edit()
                .putString("host", host == null ? "" : host.trim())
                .putInt("port", port <= 0 ? 7788 : port)
                .putString("token", token == null ? "" : token.trim())
                .putString("theme", theme == null ? "light" : theme)
                .apply();
    }

    public void vaultName(String name) {
        sp.edit().putString("vault_name", name == null ? "vault" : name).apply();
    }

    public void lastSync(long at, String summary) {
        sp.edit().putLong("last_sync", at).putString("last_sync_summary", summary).apply();
    }

    public String json() {
        StringBuilder b = new StringBuilder();
        b.append('{');
        b.append("\"host\":\"").append(escape(host())).append("\",");
        b.append("\"port\":").append(port()).append(',');
        b.append("\"token\":\"").append(escape(token())).append("\",");
        b.append("\"theme\":\"").append(escape(theme())).append("\",");
        b.append("\"version\":\"").append(escape(Build.versionName(ctx))).append("\",");
        b.append("\"versionCode\":").append(Build.versionCode(ctx)).append(',');
        b.append("\"vault\":\"").append(escape(vaultName())).append("\",");
        b.append("\"lastSync\":").append(lastSync()).append(',');
        b.append("\"lastSyncSummary\":\"").append(escape(lastSyncSummary())).append('"');
        b.append('}');
        return b.toString();
    }

    private static String escape(String s) {
        if (s == null) return "";
        return s.replace("\\", "\\\\").replace("\"", "\\\"").replace("\n", " ");
    }
}
