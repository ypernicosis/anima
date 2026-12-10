import ai.anima.ateliet.Json;
import ai.anima.ateliet.Sync;
import ai.anima.ateliet.Vault;

import java.io.File;
import java.io.FileOutputStream;
import java.net.InetSocketAddress;
import java.net.Socket;
import java.nio.charset.Charset;
import java.util.Map;

/**
 * Teste de ponta a ponta do sync: sobe o `vaultd` de verdade, usa o mesmo
 * Sync.java que vai dentro do APK e verifica os quatro casos que importam:
 * primeira cópia, mudança num lado, conflito e remoção.
 *
 *   java SyncTest <caminho do vaultd> <porta> <token>
 */
public final class SyncTest {

    private static int pass = 0;
    private static int fail = 0;

    public static void main(String[] args) throws Exception {
        if (args.length < 3) {
            System.err.println("uso: SyncTest <vaultd> <porta> <token>");
            System.exit(2);
        }
        String bin = args[0];
        int port = Integer.parseInt(args[1]);
        String token = args[2];

        File server = dir("vaultd-server");
        File phone = dir("ateliet-phone");

        Process proc = new ProcessBuilder(bin,
                "--vault", server.getAbsolutePath(),
                "--port", String.valueOf(port),
                "--token", token)
                .redirectErrorStream(true)
                .redirectOutput(new File(server.getParentFile(), "vaultd.log"))
                .start();

        try {
            waitPort(port, 8000);

            // --- 1. primeira cópia: tudo do celular sobe
            write(new File(phone, "Notas/primeira.md"), "# primeira\n\nola\n");
            write(new File(phone, "Anexos/nota.txt"), "anexo");
            Map<String, Object> r1 = sync(phone, port, token);
            check("1 sync inicial", r1, "pushed", 2);
            check("1 arquivo no servidor", exists(server, "Notas/primeira.md"), true);
            check("1 anexo no servidor", exists(server, "Anexos/nota.txt"), true);

            // --- 2. mudança só no Mac: desce
            write(new File(server, "Notas/primeira.md"), "# primeira\n\nmudou no mac\n");
            Map<String, Object> r2 = sync(phone, port, token);
            check("2 puxou do Mac", r2, "pulled", 1);
            check("2 conteudo do Mac no celular",
                    read(new File(phone, "Notas/primeira.md")).contains("mudou no mac"), true);

            // --- 3. os dois mudaram: o mais recente vence, sem arquivo de conflito
            write(new File(phone, "Notas/primeira.md"), "# primeira\n\nescrito no celular\n");
            Thread.sleep(1200);
            write(new File(server, "Notas/primeira.md"), "# primeira\n\nescrito no mac\n");
            Map<String, Object> r3 = sync(phone, port, token);
            check("3 conflito resolvido", r3, "conflicts", 1);
            check("3 celular fica com a versao do Mac",
                    read(new File(phone, "Notas/primeira.md")).contains("escrito no mac"), true);
            check("3 nenhum arquivo (conflito) no vault",
                    new File(phone, "Notas/primeira (conflito do celular).md").isFile(), false);
            check("3 versao que perdeu vai para descartes",
                    stashContains(phone, "escrito no celular"), true);

            // --- 4. o Mac apagou um arquivo intocado: apaga no celular
            new File(server, "Anexos/nota.txt").delete();
            Map<String, Object> r4 = sync(phone, port, token);
            check("4 apagou no celular", r4, "deleted", 1);
            check("4 arquivo sumiu", exists(phone, "Anexos/nota.txt"), false);

            // --- 6. o celular escreveu por último: o Mac recebe
            write(new File(phone, "Notas/segunda.md"), "# segunda\n\ndo celular\n");
            Map<String, Object> r6 = sync(phone, port, token);
            check("6 enviou para o Mac", r6, "pushed", 1);
            check("6 Mac tem a versao do celular",
                    read(new File(server, "Notas/segunda.md")).contains("do celular"), true);

            // --- 5. o sync seguinte não faz nada (estado estável)
            Map<String, Object> r5 = sync(phone, port, token);
            check("5 estavel: nada baixado", r5, "pulled", 0);
            check("5 estavel: nada enviado", r5, "pushed", 0);

        } finally {
            proc.destroy();
        }

        System.out.println();
        System.out.println(pass + " passaram, " + fail + " falharam");
        System.exit(fail == 0 ? 0 : 1);
    }

    private static Map<String, Object> sync(File root, int port, String token) {
        String json = Sync.run(root, "127.0.0.1", port, token);
        System.out.println("   sync → " + json);
        return Json.obj(Json.parse(json));
    }

    private static void check(String name, Map<String, Object> result, String key, long expected) {
        long got = Json.num(result.get(key), -1);
        report(name, got == expected, key + "=" + got + " (esperado " + expected + ")");
    }

    private static void check(String name, boolean ok, boolean expected) {
        report(name, ok == expected, String.valueOf(ok));
    }

    private static void report(String name, boolean ok, String detail) {
        if (ok) {
            pass++;
            System.out.println("ok   " + name);
        } else {
            fail++;
            System.out.println("FAIL " + name + "  [" + detail + "]");
        }
    }

    private static void waitPort(int port, long ms) throws Exception {
        long end = System.currentTimeMillis() + ms;
        while (System.currentTimeMillis() < end) {
            try {
                Socket s = new Socket();
                s.connect(new InetSocketAddress("127.0.0.1", port), 250);
                s.close();
                return;
            } catch (Exception e) {
                Thread.sleep(100);
            }
        }
        throw new IllegalStateException("vaultd não abriu a porta " + port);
    }

    private static File dir(String name) throws Exception {
        File f = new File(System.getProperty("java.io.tmpdir"), name + "-" + System.nanoTime());
        f.mkdirs();
        return f;
    }

    private static void write(File f, String text) throws Exception {
        File parent = f.getParentFile();
        if (parent != null) parent.mkdirs();
        FileOutputStream out = new FileOutputStream(f);
        try {
            out.write(text.getBytes("UTF-8"));
        } finally {
            out.close();
        }
    }

    private static String read(File f) throws Exception {
        return new String(Vault.readBytes(f), Charset.forName("UTF-8"));
    }

    private static boolean stashContains(File root, String text) throws Exception {
        File dir = new File(root, ".ateliet-sync/descartes");
        File[] kids = dir.listFiles();
        if (kids == null) return false;
        for (File f : kids) {
            if (read(f).contains(text)) return true;
        }
        return false;
    }

    private static boolean exists(File root, String path) {
        return new File(root, path).isFile();
    }
}
