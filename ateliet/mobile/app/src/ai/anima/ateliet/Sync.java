package ai.anima.ateliet;

import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.HttpURLConnection;
import java.net.URL;
import java.net.URLEncoder;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.HashSet;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Set;

/**
 * O sync do cofre com o `vaultd` do Mac, em três vias (base, celular, Mac).
 *
 * Regras:
 * - só um lado mudou → transfere;
 * - os dois mudaram → guarda a versão do celular como "(conflito do celular)"
 *   e traz a do Mac, para as duas sobreviverem nos dois lados;
 * - um lado apagou e o outro não mudou → apaga do outro;
 * - arquivo novo de um lado → copia.
 *
 * Sem Android aqui: o mesmo código roda no teste da JVM.
 */
public final class Sync {

    public static final String STATE = ".ateliet-sync.json";

    private Sync() {}

    public static String run(File root, String host, int port, String token) {
        long t0 = System.currentTimeMillis();
        int pulled = 0, pushed = 0, conflicts = 0, deleted = 0;
        List<String> errors = new ArrayList<String>();

        Map<String, String> base = loadBase(root);
        Map<String, Cache> cache = loadCache(root);
        Map<String, Remote> remote;
        try {
            remote = manifest(host, port, token);
        } catch (Exception e) {
            return result(false, 0, 0, 0, 0, e.getMessage(), t0);
        }

        Map<String, File> local = scan(root);
        Set<String> paths = new HashSet<String>();
        paths.addAll(remote.keySet());
        paths.addAll(local.keySet());
        paths.addAll(base.keySet());

        Map<String, String> next = new HashMap<String, String>();
        List<String> ordered = new ArrayList<String>(paths);
        java.util.Collections.sort(ordered);

        for (String path : ordered) {
            Remote r = remote.get(path);
            File l = local.get(path);
            String b = base.get(path);
            String lsha = l == null ? null : localSha(l, path, cache);

            try {
                if (r != null && l == null) {
                    if (b != null && b.equals(r.sha)) {
                        if (httpDelete(host, port, token, path)) deleted++;
                    } else {
                        download(host, port, token, path, new File(root, path), r.mtime);
                        pulled++;
                        next.put(path, r.sha);
                    }
                    continue;
                }

                if (r == null && l != null) {
                    if (b != null && b.equals(lsha)) {
                        if (l.delete()) deleted++;
                    } else {
                        upload(host, port, token, path, l);
                        pushed++;
                        next.put(path, lsha);
                    }
                    continue;
                }

                if (r != null && l != null) {
                    if (r.sha.equals(lsha)) {
                        next.put(path, r.sha);
                        continue;
                    }
                    if (b == null) {
                        conflicts++;
                        if (resolveConflict(root, host, port, token, path, l, r, lsha)) {
                            next.put(path, lsha);
                        } else {
                            next.put(path, r.sha);
                        }
                        continue;
                    }
                    boolean remoteChanged = !b.equals(r.sha);
                    boolean localChanged = !b.equals(lsha);
                    if (remoteChanged && localChanged) {
                        conflicts++;
                        if (resolveConflict(root, host, port, token, path, l, r, lsha)) {
                            next.put(path, lsha);
                        } else {
                            next.put(path, r.sha);
                        }
                    } else if (remoteChanged) {
                        download(host, port, token, path, l, r.mtime);
                        pulled++;
                        next.put(path, r.sha);
                    } else if (localChanged) {
                        upload(host, port, token, path, l);
                        pushed++;
                        next.put(path, lsha);
                    } else {
                        next.put(path, r.sha);
                    }
                }
            } catch (Exception e) {
                errors.add(path + ": " + e.getMessage());
            }
        }

        saveState(root, next, cache);
        boolean ok = errors.isEmpty();
        return result(ok, pulled, pushed, conflicts, deleted,
                ok ? null : errors.get(0), t0);
    }

    /**
     * Os dois lados mudaram: quem escreveu por último vence, e a versão que
     * perdeu vai para `.ateliet-sync/descartes/` (fora do vault e do sync).
     * Nenhum arquivo "(conflito)" aparece nas notas.
     *
     * @return true se o celular venceu (e o conteúdo local deve subir).
     */
    private static boolean resolveConflict(File root, String host, int port, String token,
                                           String path, File localFile, Remote r, String localSha)
            throws IOException {
        long localMs = localFile.lastModified();
        long remoteMs = r.mtime * 1000L;
        boolean localWins = localMs >= remoteMs;

        if (localWins) {
            File keep = stash(root, path, "mac");
            download(host, port, token, path, keep, 0);
            upload(host, port, token, path, localFile);
            return true;
        }

        File keep = stash(root, path, "celular");
        Vault.writeBytes(keep, Vault.readBytes(localFile));
        download(host, port, token, path, localFile, r.mtime);
        return false;
    }

    private static File stash(File root, String path, String who) {
        File dir = new File(root, ".ateliet-sync/descartes");
        dir.mkdirs();
        String flat = path.replace('/', '_');
        File f = new File(dir, System.currentTimeMillis() + "-" + who + "-" + flat);
        int n = 2;
        while (f.exists()) {
            f = new File(dir, System.currentTimeMillis() + "-" + who + "-" + n + "-" + flat);
            n++;
        }
        return f;
    }

    private static String result(boolean ok, int pulled, int pushed, int conflicts,
                                 int deleted, String error, long t0) {
        Map<String, Object> m = new LinkedHashMap<String, Object>();
        m.put("ok", ok);
        m.put("pulled", pulled);
        m.put("pushed", pushed);
        m.put("conflicts", conflicts);
        m.put("deleted", deleted);
        m.put("ms", System.currentTimeMillis() - t0);
        m.put("error", error);
        return Json.stringify(m);
    }

    // ---------------------------------------------------------------- rede

    private static Map<String, Remote> manifest(String host, int port, String token)
            throws IOException {
        String body = new String(httpGet(url(host, port, "/manifest"), token), "UTF-8");
        Map<String, Remote> out = new HashMap<String, Remote>();
        Object root = Json.parse(body);
        Object files = Json.obj(root).get("files");
        if (files == null) return out;
        for (Object o : Json.arr(files)) {
            Map<String, Object> f = Json.obj(o);
            Remote r = new Remote();
            r.path = Json.str(f.get("path"), "");
            r.sha = Json.str(f.get("sha256"), "");
            r.size = Json.num(f.get("size"), 0);
            r.mtime = Json.num(f.get("mtime"), 0);
            if (!r.path.isEmpty()) out.put(r.path, r);
        }
        return out;
    }

    private static void download(String host, int port, String token, String path,
                                 File dest, long mtime) throws IOException {
        File parent = dest.getParentFile();
        if (parent != null) parent.mkdirs();
        HttpURLConnection c = open(url(host, port, "/file?path=" + encodePath(path)), "GET", token);
        int code = c.getResponseCode();
        if (code != 200) {
            c.disconnect();
            throw new IOException("HTTP " + code + " ao baixar " + path);
        }
        InputStream in = c.getInputStream();
        FileOutputStream out = new FileOutputStream(dest);
        try {
            copy(in, out);
        } finally {
            in.close();
            out.close();
            c.disconnect();
        }
        if (mtime > 0) dest.setLastModified(mtime * 1000L);
    }

    private static void upload(String host, int port, String token, String path, File file)
            throws IOException {
        long len = file.length();
        HttpURLConnection c = open(url(host, port, "/file?path=" + encodePath(path)), "PUT", token);
        c.setDoOutput(true);
        c.setFixedLengthStreamingMode(len);
        c.setRequestProperty("Content-Type", "application/octet-stream");
        OutputStream out = c.getOutputStream();
        FileInputStream in = new FileInputStream(file);
        try {
            copy(in, out);
        } finally {
            in.close();
            out.close();
        }
        int code = c.getResponseCode();
        c.disconnect();
        if (code != 200) throw new IOException("HTTP " + code + " ao enviar " + path);
    }

    private static boolean httpDelete(String host, int port, String token, String path) {
        try {
            HttpURLConnection c = open(url(host, port, "/file?path=" + encodePath(path)), "DELETE", token);
            int code = c.getResponseCode();
            c.disconnect();
            return code == 200;
        } catch (IOException e) {
            return false;
        }
    }

    private static byte[] httpGet(String url, String token) throws IOException {
        HttpURLConnection c = open(url, "GET", token);
        int code = c.getResponseCode();
        if (code != 200) {
            c.disconnect();
            throw new IOException("HTTP " + code + " em " + url);
        }
        InputStream in = c.getInputStream();
        java.io.ByteArrayOutputStream out = new java.io.ByteArrayOutputStream();
        try {
            copy(in, out);
        } finally {
            in.close();
            c.disconnect();
        }
        return out.toByteArray();
    }

    private static HttpURLConnection open(String url, String method, String token)
            throws IOException {
        HttpURLConnection c = (HttpURLConnection) new URL(url).openConnection();
        c.setRequestMethod(method);
        c.setConnectTimeout(5000);
        c.setReadTimeout(120000);
        c.setRequestProperty("X-Token", token == null ? "" : token);
        c.setUseCaches(false);
        return c;
    }

    private static String url(String host, int port, String path) {
        String h = host.trim();
        if (h.startsWith("http://")) h = h.substring(7);
        if (h.endsWith("/")) h = h.substring(0, h.length() - 1);
        return "http://" + h + ":" + port + path;
    }

    private static String encodePath(String path) {
        StringBuilder b = new StringBuilder();
        for (String part : path.split("/")) {
            if (part.isEmpty()) continue;
            if (b.length() > 0) b.append('/');
            try {
                b.append(URLEncoder.encode(part, "UTF-8").replace("+", "%20"));
            } catch (Exception e) {
                b.append(part);
            }
        }
        return b.toString();
    }

    private static void copy(InputStream in, OutputStream out) throws IOException {
        byte[] buf = new byte[64 * 1024];
        int n;
        while ((n = in.read(buf)) > 0) out.write(buf, 0, n);
    }

    // ---------------------------------------------------------------- disco

    static Map<String, File> scan(File root) {
        Map<String, File> out = new HashMap<String, File>();
        walk(root, root, out);
        return out;
    }

    private static void walk(File root, File dir, Map<String, File> out) {
        File[] kids = dir.listFiles();
        if (kids == null) return;
        for (File f : kids) {
            String name = f.getName();
            if (name.equals(".git") || name.equals(".trash") || name.equals("node_modules")
                    || name.equals(".DS_Store") || name.startsWith(".ateliet-sync")) {
                continue;
            }
            if (f.isDirectory()) {
                walk(root, f, out);
            } else if (f.isFile()) {
                String rel = relative(root, f);
                if (!rel.isEmpty()) out.put(rel, f);
            }
        }
    }

    private static String relative(File root, File f) {
        String base = root.getAbsolutePath();
        String full = f.getAbsolutePath();
        if (full.startsWith(base + File.separator)) {
            return full.substring(base.length() + 1).replace(File.separatorChar, '/');
        }
        return "";
    }

    static Map<String, String> loadBase(File root) {
        return loadSection(root, "files");
    }

    static Map<String, Cache> loadCache(File root) {
        Map<String, Cache> out = new HashMap<String, Cache>();
        File f = new File(root, STATE);
        if (!f.isFile()) return out;
        try {
            Map<String, Object> o = Json.obj(Json.parse(new String(Vault.readBytes(f), "UTF-8")));
            Object c = o.get("cache");
            if (c == null) return out;
            for (Map.Entry<String, Object> e : Json.obj(c).entrySet()) {
                Map<String, Object> v = Json.obj(e.getValue());
                Cache ce = new Cache();
                ce.size = Json.num(v.get("size"), -1);
                ce.mtime = Json.num(v.get("mtime"), -1);
                ce.sha = Json.str(v.get("sha"), "");
                out.put(e.getKey(), ce);
            }
        } catch (Exception ignored) {
        }
        return out;
    }

    static Map<String, String> loadSection(File root, String section) {
        Map<String, String> out = new HashMap<String, String>();
        File f = new File(root, STATE);
        if (!f.isFile()) return out;
        try {
            Map<String, Object> o = Json.obj(Json.parse(new String(Vault.readBytes(f), "UTF-8")));
            Object files = o.get(section);
            if (files != null) {
                for (Map.Entry<String, Object> e : Json.obj(files).entrySet()) {
                    out.put(e.getKey(), String.valueOf(e.getValue()));
                }
            }
        } catch (Exception e) {
            // estado corrompido: recomeça (o primeiro sync vira transferência)
        }
        return out;
    }

    static void saveState(File root, Map<String, String> base, Map<String, Cache> cache) {
        Map<String, Object> files = new LinkedHashMap<String, Object>();
        List<String> keys = new ArrayList<String>(base.keySet());
        java.util.Collections.sort(keys);
        for (String k : keys) files.put(k, base.get(k));

        Map<String, Object> cached = new LinkedHashMap<String, Object>();
        List<String> ckeys = new ArrayList<String>(cache.keySet());
        java.util.Collections.sort(ckeys);
        for (String k : ckeys) {
            Cache c = cache.get(k);
            if (c == null || c.sha == null || c.sha.isEmpty()) continue;
            Map<String, Object> v = new LinkedHashMap<String, Object>();
            v.put("size", c.size);
            v.put("mtime", c.mtime);
            v.put("sha", c.sha);
            cached.put(k, v);
        }

        Map<String, Object> rootObj = new LinkedHashMap<String, Object>();
        rootObj.put("version", 2);
        rootObj.put("files", files);
        rootObj.put("cache", cached);
        try {
            Vault.writeBytes(new File(root, STATE),
                    Json.stringify(rootObj).getBytes("UTF-8"));
        } catch (IOException e) {
            // sem estado: o próximo sync vira transferência, não perda
        }
    }

    /** Hash com cache por (tamanho, mtime): o sync repetido não relê o vault. */
    private static String localSha(File f, String path, Map<String, Cache> cache) {
        Cache c = cache.get(path);
        long size = f.length();
        long mtime = f.lastModified();
        if (c != null && c.size == size && c.mtime == mtime && c.sha != null && !c.sha.isEmpty()) {
            return c.sha;
        }
        String sha = Vault.sha256(f);
        Cache ce = new Cache();
        ce.size = size;
        ce.mtime = mtime;
        ce.sha = sha;
        cache.put(path, ce);
        return sha;
    }

    static final class Cache {
        long size;
        long mtime;
        String sha;
    }

    private static final class Remote {
        String path;
        String sha;
        long size;
        long mtime;
    }
}
