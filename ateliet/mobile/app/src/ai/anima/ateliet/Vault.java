package ai.anima.ateliet;

import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.security.MessageDigest;
import java.util.ArrayList;
import java.util.Collections;
import java.util.Comparator;
import java.util.List;

/** O cofre no celular: um diretório de arquivos Markdown, igual ao do Mac. */
public final class Vault {

    private final File root;

    public Vault(File root) {
        this.root = root;
    }

    public File root() {
        return root;
    }

    public boolean isEmpty() {
        for (File f : all()) {
            if (f.isFile()) return false;
        }
        return true;
    }

    public void ensure(boolean welcome) {
        if (!root.exists()) root.mkdirs();
        if (!welcome) return;
        File note = new File(root, "Bem-vindo.md");
        if (!note.exists()) {
            write("Bem-vindo.md",
                    "# Bem-vindo ao ateliet\n\n"
                            + "Este é o seu vault no celular. Ele sincroniza com o Mac pela rede local.\n\n"
                            + "## Começando\n\n"
                            + "- Toque em **+** para criar uma nota.\n"
                            + "- Toque em **sincronizar** e informe o endereço do Mac.\n"
                            + "- O botão **atualizar** baixa uma versão nova do app quando houver.\n\n"
                            + "> [!nota] O mesmo vault, dois lugares\n"
                            + "> As notas que você escrever aqui chegam ao Mac no próximo sync — e as do Mac chegam aqui.\n");
        }
    }

    /** Um caminho relativo seguro; null se tentar escapar do cofre. */
    public File resolve(String path) {
        if (path == null) return null;
        String p = path.replace('\\', '/');
        while (p.startsWith("/")) p = p.substring(1);
        if (p.isEmpty()) return root;
        File f = new File(root, p);
        try {
            String base = root.getCanonicalPath();
            String full = f.getCanonicalPath();
            if (full.equals(base) || full.startsWith(base + File.separator)) {
                return f;
            }
        } catch (IOException e) {
            return null;
        }
        return null;
    }

    public String read(String path) {
        File f = resolve(path);
        if (f == null || !f.isFile()) return null;
        return new String(readBytes(f), java.nio.charset.Charset.forName("UTF-8"));
    }

    public boolean write(String path, String text) {
        File f = resolve(path);
        if (f == null) return false;
        File parent = f.getParentFile();
        if (parent != null) parent.mkdirs();
        try {
            FileOutputStream out = new FileOutputStream(f);
            try {
                out.write(text.getBytes("UTF-8"));
            } finally {
                out.close();
            }
            return true;
        } catch (IOException e) {
            return false;
        }
    }

    public boolean delete(String path) {
        File f = resolve(path);
        return f != null && f.isFile() && f.delete();
    }

    public boolean rename(String from, String to) {
        File a = resolve(from);
        File b = resolve(to);
        if (a == null || b == null || !a.isFile()) return false;
        File parent = b.getParentFile();
        if (parent != null) parent.mkdirs();
        return a.renameTo(b);
    }

    /** Notas para a lista: só Markdown, sem pastas ocultas. */
    public List<File> notes() {
        List<File> out = new ArrayList<File>();
        walk(root, out, true);
        Collections.sort(out, new Comparator<File>() {
            public int compare(File a, File b) {
                return Long.compare(b.lastModified(), a.lastModified());
            }
        });
        return out;
    }

    /** Pastas para o explorador (sem as ocultas). */
    public List<File> dirs() {
        List<File> out = new ArrayList<File>();
        walkDirs(root, out);
        return out;
    }

    private void walkDirs(File dir, List<File> out) {
        File[] kids = dir.listFiles();
        if (kids == null) return;
        for (File f : kids) {
            if (!f.isDirectory()) continue;
            String name = f.getName();
            if (name.startsWith(".") || name.equals("node_modules")) continue;
            out.add(f);
            walkDirs(f, out);
        }
    }

    /** Os primeiros bytes de uma nota, para a prévia da lista. */
    public String head(String path, int bytes) {
        File f = resolve(path);
        if (f == null || !f.isFile()) return "";
        try {
            java.io.FileInputStream in = new java.io.FileInputStream(f);
            try {
                byte[] buf = new byte[Math.max(1, Math.min(bytes, 32768))];
                int n = in.read(buf);
                if (n <= 0) return "";
                return new String(buf, 0, n, "UTF-8");
            } finally {
                in.close();
            }
        } catch (Exception e) {
            return "";
        }
    }

    /** Tudo o que o sync leva em conta. */
    public List<File> all() {
        List<File> out = new ArrayList<File>();
        walk(root, out, false);
        return out;
    }

    private void walk(File dir, List<File> out, boolean notesOnly) {
        File[] kids = dir.listFiles();
        if (kids == null) return;
        for (File f : kids) {
            String name = f.getName();
            if (name.equals(".git") || name.equals(".trash") || name.equals("node_modules")
                    || name.equals(".DS_Store") || name.startsWith(".ateliet-sync")) {
                continue;
            }
            if (f.isDirectory()) {
                if (name.startsWith(".") && !name.equals(".obsidian")) continue;
                walk(f, out, notesOnly);
            } else if (f.isFile()) {
                if (notesOnly) {
                    if (name.endsWith(".md")) out.add(f);
                } else {
                    out.add(f);
                }
            }
        }
    }

    public String relative(File f) {
        try {
            String base = root.getCanonicalPath();
            String full = f.getCanonicalPath();
            if (full.startsWith(base + File.separator)) {
                return full.substring(base.length() + 1).replace(File.separatorChar, '/');
            }
        } catch (IOException e) {
            // cai no nome
        }
        return f.getName();
    }

    public static byte[] readBytes(File f) {
        try {
            InputStream in = new FileInputStream(f);
            try {
                long len = f.length();
                byte[] buf = new byte[(int) Math.min(len, Integer.MAX_VALUE)];
                int off = 0;
                while (off < buf.length) {
                    int n = in.read(buf, off, buf.length - off);
                    if (n < 0) break;
                    off += n;
                }
                if (off == buf.length) return buf;
                byte[] cut = new byte[off];
                System.arraycopy(buf, 0, cut, 0, off);
                return cut;
            } finally {
                in.close();
            }
        } catch (IOException e) {
            return new byte[0];
        }
    }

    public static void writeBytes(File f, byte[] data) throws IOException {
        File parent = f.getParentFile();
        if (parent != null) parent.mkdirs();
        FileOutputStream out = new FileOutputStream(f);
        try {
            out.write(data);
        } finally {
            out.close();
        }
    }

    public static String sha256(File f) {
        try {
            MessageDigest md = MessageDigest.getInstance("SHA-256");
            InputStream in = new FileInputStream(f);
            try {
                byte[] buf = new byte[64 * 1024];
                int n;
                while ((n = in.read(buf)) > 0) md.update(buf, 0, n);
            } finally {
                in.close();
            }
            byte[] d = md.digest();
            StringBuilder b = new StringBuilder();
            for (byte x : d) b.append(String.format("%02x", x));
            return b.toString();
        } catch (Exception e) {
            return "";
        }
    }

    public static String sha256(byte[] data) {
        try {
            MessageDigest md = MessageDigest.getInstance("SHA-256");
            byte[] d = md.digest(data);
            StringBuilder b = new StringBuilder();
            for (byte x : d) b.append(String.format("%02x", x));
            return b.toString();
        } catch (Exception e) {
            return "";
        }
    }
}
