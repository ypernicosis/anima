package ai.anima.launcher;

import android.content.Context;
import android.content.SharedPreferences;

/** Onde está o vaultd do Mac: endereço, porta e token. */
public final class Prefs {

    private final SharedPreferences sp;

    public Prefs(Context c) {
        sp = c.getSharedPreferences("anima", Context.MODE_PRIVATE);
    }

    public String host() { return sp.getString("host", ""); }
    public int port() { return sp.getInt("port", 7788); }
    public String token() { return sp.getString("token", ""); }

    public void save(String host, int port, String token) {
        sp.edit()
                .putString("host", host == null ? "" : host.trim())
                .putInt("port", port <= 0 ? 7788 : port)
                .putString("token", token == null ? "" : token.trim())
                .apply();
    }
}
