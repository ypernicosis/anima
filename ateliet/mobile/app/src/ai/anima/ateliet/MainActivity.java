package ai.anima.ateliet;

import android.app.Activity;
import android.content.Intent;
import android.graphics.Color;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.view.View;
import android.view.Window;
import android.webkit.JavascriptInterface;
import android.webkit.JsPromptResult;
import android.webkit.JsResult;
import android.webkit.WebChromeClient;
import android.webkit.WebSettings;
import android.webkit.WebView;
import android.webkit.WebViewClient;

import java.io.File;
import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;

/**
 * O ateliet no Android: o cofre fica em filesDir/vault e a interface é a
 * mesma página do app (assets/www), desenhada para o toque. O que precisa do
 * sistema — arquivos, sync, atualização do APK — passa pela ponte `Ateliet`.
 */
public final class MainActivity extends Activity {

    private WebView web;
    private Vault vault;
    private Prefs prefs;
    private volatile boolean syncing = false;
    private volatile String syncResult = null;

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        prefs = new Prefs(this);
        applyIntent(getIntent());
        vault = new Vault(new File(getFilesDir(), "vault"));
        vault.ensure(prefs.lastSync() == 0 && vault.isEmpty());

        Window w = getWindow();
        w.setStatusBarColor(Color.parseColor("#F4F2EC"));
        w.setNavigationBarColor(Color.parseColor("#F4F2EC"));
        if (Build.VERSION.SDK_INT >= 23) {
            w.getDecorView().setSystemUiVisibility(
                    View.SYSTEM_UI_FLAG_LIGHT_STATUS_BAR | View.SYSTEM_UI_FLAG_LIGHT_NAVIGATION_BAR);
        }

        web = new WebView(this);
        WebSettings s = web.getSettings();
        s.setJavaScriptEnabled(true);
        s.setDomStorageEnabled(true);
        s.setAllowFileAccess(true);
        s.setAllowContentAccess(true);
        s.setSupportZoom(false);
        s.setBuiltInZoomControls(false);
        s.setTextZoom(100);
        s.setMediaPlaybackRequiresUserGesture(true);
        s.setCacheMode(WebSettings.LOAD_NO_CACHE);
        web.clearCache(true);
        web.setBackgroundColor(Color.parseColor("#F4F2EC"));
        web.setOverScrollMode(View.OVER_SCROLL_NEVER);

        web.addJavascriptInterface(new Bridge(), "Ateliet");
        web.setWebChromeClient(new WebChromeClient() {
            @Override
            public boolean onConsoleMessage(android.webkit.ConsoleMessage m) {
                android.util.Log.d("ateliet", m.sourceId() + ":" + m.lineNumber() + " " + m.message());
                return true;
            }

            @Override
            public boolean onJsAlert(WebView v, String url, String msg, final JsResult result) {
                new android.app.AlertDialog.Builder(MainActivity.this)
                        .setMessage(msg)
                        .setPositiveButton("ok", (d, w) -> result.confirm())
                        .setCancelable(false)
                        .show();
                return true;
            }

            @Override
            public boolean onJsConfirm(WebView v, String url, String msg, final JsResult result) {
                new android.app.AlertDialog.Builder(MainActivity.this)
                        .setMessage(msg)
                        .setPositiveButton("ok", (d, w) -> result.confirm())
                        .setNegativeButton("cancelar", (d, w) -> result.cancel())
                        .setCancelable(false)
                        .show();
                return true;
            }

            @Override
            public boolean onJsPrompt(WebView v, String url, String msg, String value,
                                      final JsPromptResult result) {
                final android.widget.EditText input = new android.widget.EditText(MainActivity.this);
                input.setText(value == null ? "" : value);
                input.setSingleLine(true);
                new android.app.AlertDialog.Builder(MainActivity.this)
                        .setMessage(msg)
                        .setView(input)
                        .setPositiveButton("ok", (d, w) -> result.confirm(input.getText().toString()))
                        .setNegativeButton("cancelar", (d, w) -> result.cancel())
                        .setOnCancelListener(d -> result.cancel())
                        .show();
                return true;
            }
        });
        web.setWebViewClient(new WebViewClient() {
            @Override
            public boolean shouldOverrideUrlLoading(WebView view, String url) {
                if (url.startsWith("file://")) return false;
                try {
                    startActivity(new Intent(Intent.ACTION_VIEW, Uri.parse(url)));
                } catch (Exception ignored) {
                }
                return true;
            }
        });

        web.loadUrl("file:///android_asset/www/index.html");
        setContentView(web);
    }

    @Override
    protected void onResume() {
        super.onResume();
        if (web != null) {
            web.evaluateJavascript("window.atelietResume && window.atelietResume()", null);
        }
    }

    @Override
    protected void onNewIntent(Intent it) {
        super.onNewIntent(it);
        setIntent(it);
        applyIntent(it);
    }

    /** A anima (ou um `am start`) pode trazer o endereço do Mac junto. */
    private void applyIntent(Intent it) {
        if (it == null) return;
        String host = it.getStringExtra("host");
        if (host != null && !host.isEmpty()) {
            prefs.save(host, it.getIntExtra("port", 7788), it.getStringExtra("token"), prefs.theme());
        }
    }

    @Override
    public void onBackPressed() {
        web.evaluateJavascript(
                "(window.atelietBack && window.atelietBack()) === true",
                value -> {
                    if (!"true".equals(value)) {
                        MainActivity.super.onBackPressed();
                    }
                });
    }

    /** A ponte que a página chama: tudo devolve JSON em texto. */
    public final class Bridge {

        @JavascriptInterface
        public String boot() {
            try {
                Map<String, Object> out = new LinkedHashMap<String, Object>();
                out.put("ok", true);
                out.put("vault", vault.root().getName());
                out.put("path", vault.root().getAbsolutePath());
                out.put("prefs", Json.parse(prefs.json()));
                out.put("notes", notesJson());
                out.put("dirs", dirsJson());
                return Json.stringify(out);
            } catch (Throwable t) {
                Map<String, Object> out = new LinkedHashMap<String, Object>();
                out.put("ok", false);
                out.put("error", t.toString());
                return Json.stringify(out);
            }
        }

        @JavascriptInterface
        public String diag() {
            Map<String, Object> out = new LinkedHashMap<String, Object>();
            out.put("path", vault.root().getAbsolutePath());
            out.put("exists", vault.root().exists());
            out.put("all", vault.all().size());
            out.put("notes", vault.notes().size());
            return Json.stringify(out);
        }

        @JavascriptInterface
        public String notes() {
            return Json.stringify(notesJson());
        }

        @JavascriptInterface
        public String dirs() {
            return Json.stringify(dirsJson());
        }

        @JavascriptInterface
        public String peek(String path, int bytes) {
            return vault.head(path, bytes);
        }

        @JavascriptInterface
        public String read(String path) {
            String text = vault.read(path);
            return text == null ? "" : text;
        }

        @JavascriptInterface
        public String write(String path, String text) {
            boolean ok = vault.write(path, text);
            Map<String, Object> out = new LinkedHashMap<String, Object>();
            out.put("ok", ok);
            out.put("path", path);
            return Json.stringify(out);
        }

        @JavascriptInterface
        public String remove(String path) {
            Map<String, Object> out = new LinkedHashMap<String, Object>();
            out.put("ok", vault.delete(path));
            out.put("path", path);
            return Json.stringify(out);
        }

        @JavascriptInterface
        public String rename(String from, String to) {
            Map<String, Object> out = new LinkedHashMap<String, Object>();
            out.put("ok", vault.rename(from, to));
            out.put("path", to);
            return Json.stringify(out);
        }

        @JavascriptInterface
        public String create(String name, String folder) {
            String clean = name == null ? "" : name.trim();
            if (clean.isEmpty()) clean = "sem titulo";
            clean = clean.replaceAll("[\\\\/:*?\"<>|]", "-");
            if (!clean.endsWith(".md")) clean += ".md";
            String base = folder == null || folder.isEmpty() ? "" : folder + "/";
            String path = base + clean;
            int n = 2;
            while (vault.resolve(path) != null && vault.resolve(path).exists()) {
                path = base + clean.substring(0, clean.length() - 3) + " " + n + ".md";
                n++;
            }
            vault.write(path, "# " + clean.substring(0, clean.length() - 3) + "\n\n");
            Map<String, Object> out = new LinkedHashMap<String, Object>();
            out.put("ok", true);
            out.put("path", path);
            return Json.stringify(out);
        }

        @JavascriptInterface
        public String startSync(final String host, final int port, final String token) {
            if (syncing) return "{\"started\":false,\"running\":true}";
            syncing = true;
            syncResult = null;
            new Thread(new Runnable() {
                public void run() {
                    String r = Sync.run(vault.root(), host, port, token);
                    if (r.contains("\"ok\":true")) {
                        String name = remoteVaultName(host, port, token);
                        if (name != null && !name.isEmpty()) prefs.vaultName(name);
                    }
                    try {
                        Map<String, Object> res = Json.obj(Json.parse(r));
                        prefs.lastSync(System.currentTimeMillis(), r);
                        res.put("at", prefs.lastSync());
                        r = Json.stringify(res);
                    } catch (Exception ignored) {
                    }
                    syncResult = r;
                    syncing = false;
                }
            }).start();
            return "{\"started\":true}";
        }

        private String remoteVaultName(String host, int port, String token) {
            try {
                java.net.HttpURLConnection c = (java.net.HttpURLConnection)
                        new java.net.URL("http://" + host + ":" + port + "/health").openConnection();
                c.setConnectTimeout(4000);
                c.setReadTimeout(8000);
                c.setRequestProperty("X-Token", token);
                java.io.InputStream in = c.getInputStream();
                byte[] buf = new byte[512];
                int n = in.read(buf);
                in.close();
                c.disconnect();
                if (n <= 0) return null;
                Map<String, Object> h = Json.obj(Json.parse(new String(buf, 0, n, "UTF-8")));
                return Json.str(h.get("vault"), null);
            } catch (Exception e) {
                return null;
            }
        }

        @JavascriptInterface
        public String syncStatus() {
            if (syncing) return "{\"running\":true}";
            if (syncResult == null) return "{\"running\":false,\"result\":null}";
            return "{\"running\":false,\"result\":" + syncResult + "}";
        }

        @JavascriptInterface
        public String savePrefs(String json) {
            try {
                Map<String, Object> p = Json.obj(Json.parse(json));
                prefs.save(
                        Json.str(p.get("host"), prefs.host()),
                        (int) Json.num(p.get("port"), prefs.port()),
                        Json.str(p.get("token"), prefs.token()),
                        Json.str(p.get("theme"), prefs.theme()));
            } catch (Exception ignored) {
            }
            return prefs.json();
        }

        @JavascriptInterface
        public String prefsJson() {
            return prefs.json();
        }

        @JavascriptInterface
        public String checkUpdate() {
            return Updater.check(MainActivity.this, prefs);
        }

        @JavascriptInterface
        public String installUpdate(String apk) {
            return Updater.install(MainActivity.this, prefs, apk);
        }
    }

    private List<Object> dirsJson() {
        List<Object> list = new ArrayList<Object>();
        for (File d : vault.dirs()) list.add(vault.relative(d));
        return list;
    }

    private List<Object> notesJson() {
        List<Object> list = new ArrayList<Object>();
        for (File f : vault.notes()) {
            Map<String, Object> n = new LinkedHashMap<String, Object>();
            String rel = vault.relative(f);
            n.put("path", rel);
            n.put("name", f.getName().endsWith(".md")
                    ? f.getName().substring(0, f.getName().length() - 3)
                    : f.getName());
            n.put("dir", rel.contains("/") ? rel.substring(0, rel.lastIndexOf('/')) : "");
            n.put("mtime", f.lastModified());
            n.put("size", f.length());
            list.add(n);
        }
        return list;
    }
}
