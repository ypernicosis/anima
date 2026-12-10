package ai.anima.ateliet;

import android.content.Context;
import android.content.Intent;
import android.net.Uri;

import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.net.HttpURLConnection;
import java.net.URL;
import java.util.LinkedHashMap;
import java.util.Map;

/**
 * Botão atualizar do celular: pergunta ao vaultd do Mac qual é a versão
 * publicada, baixa o APK e abre o instalador do Android.
 */
public final class Updater {

    private Updater() {}

    public static String check(Context ctx, Prefs prefs) {
        Map<String, Object> out = new LinkedHashMap<String, Object>();
        try {
            String body = new String(get(prefs, "/app/version.json"), "UTF-8");
            Map<String, Object> v = Json.obj(Json.parse(body));
            Object entry = v.get("ateliet");
            if (entry != null) v = Json.obj(entry);
            int code = (int) Json.num(v.get("versionCode"), 0);
            String version = Json.str(v.get("version"), "?");
            String apk = Json.str(v.get("apk"), "ateliet.apk");
            out.put("ok", true);
            out.put("available", code > Build.versionCode(ctx));
            out.put("version", version);
            out.put("versionCode", code);
            out.put("apk", apk);
            out.put("current", Build.versionName(ctx));
            out.put("error", null);
        } catch (Exception e) {
            out.put("ok", false);
            out.put("available", false);
            out.put("error", e.getMessage());
        }
        return Json.stringify(out);
    }

    public static String install(Context ctx, Prefs prefs, String apkName) {
        Map<String, Object> out = new LinkedHashMap<String, Object>();
        try {
            File dest = new File(ctx.getCacheDir(), "ateliet-update.apk");
            download(prefs, "/app/apk?name=" + apkName, dest);

            Uri uri = ApkProvider.uriFor(dest);
            Intent i = new Intent(Intent.ACTION_VIEW);
            i.setDataAndType(uri, "application/vnd.android.package-archive");
            i.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
            i.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
            ctx.startActivity(i);

            out.put("ok", true);
            out.put("size", dest.length());
            out.put("error", null);
        } catch (Exception e) {
            out.put("ok", false);
            out.put("error", e.getMessage());
        }
        return Json.stringify(out);
    }

    private static byte[] get(Prefs prefs, String path) throws IOException {
        HttpURLConnection c = open(prefs, path, "GET");
        int code = c.getResponseCode();
        if (code != 200) {
            c.disconnect();
            throw new IOException("HTTP " + code);
        }
        InputStream in = c.getInputStream();
        java.io.ByteArrayOutputStream out = new java.io.ByteArrayOutputStream();
        byte[] buf = new byte[16 * 1024];
        int n;
        while ((n = in.read(buf)) > 0) out.write(buf, 0, n);
        in.close();
        c.disconnect();
        return out.toByteArray();
    }

    private static void download(Prefs prefs, String path, File dest) throws IOException {
        HttpURLConnection c = open(prefs, path, "GET");
        int code = c.getResponseCode();
        if (code != 200) {
            c.disconnect();
            throw new IOException("HTTP " + code);
        }
        InputStream in = c.getInputStream();
        FileOutputStream out = new FileOutputStream(dest);
        byte[] buf = new byte[64 * 1024];
        int n;
        try {
            while ((n = in.read(buf)) > 0) out.write(buf, 0, n);
        } finally {
            in.close();
            out.close();
            c.disconnect();
        }
    }

    private static HttpURLConnection open(Prefs prefs, String path, String method) throws IOException {
        String host = prefs.host().trim();
        if (host.startsWith("http://")) host = host.substring(7);
        if (host.endsWith("/")) host = host.substring(0, host.length() - 1);
        URL url = new URL("http://" + host + ":" + prefs.port() + path);
        HttpURLConnection c = (HttpURLConnection) url.openConnection();
        c.setRequestMethod(method);
        c.setConnectTimeout(5000);
        c.setReadTimeout(120000);
        c.setRequestProperty("X-Token", prefs.token());
        c.setUseCaches(false);
        return c;
    }
}
