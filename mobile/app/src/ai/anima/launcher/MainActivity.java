package ai.anima.launcher;

import android.app.Activity;
import android.app.AlertDialog;
import android.content.ActivityNotFoundException;
import android.content.Intent;
import android.graphics.Color;
import android.graphics.Typeface;
import android.graphics.drawable.GradientDrawable;
import android.os.Bundle;
import android.text.InputType;
import android.util.TypedValue;
import android.view.Gravity;
import android.view.View;
import android.widget.EditText;
import android.widget.LinearLayout;
import android.widget.TextView;
import android.widget.Toast;

import java.util.Map;

/**
 * A anima no Android: a porta da suíte. Escolhe o modo, guarda o endereço do
 * Mac e atualiza o próprio APK pelo vaultd.
 */
public final class MainActivity extends Activity {

    private static final String PAPER = "#F4F2EC";
    private static final String INK = "#18181C";
    private static final String MUTED = "#6B6B70";
    private static final String HAIR = "#DCD8CE";
    private static final String BLUE = "#9BD3EA";

    private Prefs prefs;
    private TextView status;

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        prefs = new Prefs(this);
        applyIntent(getIntent());

        LinearLayout root = new LinearLayout(this);
        root.setOrientation(LinearLayout.VERTICAL);
        root.setGravity(Gravity.CENTER_HORIZONTAL);
        root.setBackgroundColor(Color.parseColor(PAPER));
        root.setPadding(dp(28), dp(24), dp(28), dp(18));

        root.addView(weight());

        TextView wordmark = serif("anima", 44, INK);
        wordmark.setLetterSpacing(-0.01f);
        root.addView(wordmark);

        TextView sub = sans("um vault. dois jeitos de trabalhar.", 14, MUTED);
        LinearLayout.LayoutParams subLp = lp(-2, -2);
        subLp.topMargin = dp(6);
        root.addView(sub, subLp);

        root.addView(space(44));

        root.addView(card("ateliet", "pensar e escrever · notas, journal, leitor", true,
                new View.OnClickListener() {
                    public void onClick(View v) { openAteliet(); }
                }));

        root.addView(space(12));

        root.addView(card("techne", "fazer e produzir · cinco estúdios", false,
                new View.OnClickListener() {
                    public void onClick(View v) {
                        toast("o techne ainda não tem versão Android");
                    }
                }));

        root.addView(weight());

        LinearLayout footer = new LinearLayout(this);
        footer.setOrientation(LinearLayout.HORIZONTAL);
        footer.setGravity(Gravity.CENTER_VERTICAL);

        TextView update = sans("atualizar", 14, INK);
        update.setPadding(dp(4), dp(10), dp(4), dp(10));
        update.setOnClickListener(new View.OnClickListener() {
            public void onClick(View v) { checkUpdate(); }
        });
        footer.addView(update);

        status = sans("", 12, MUTED);
        LinearLayout.LayoutParams stLp = new LinearLayout.LayoutParams(0, -2, 1f);
        stLp.leftMargin = dp(10);
        footer.addView(status, stLp);

        TextView config = sans("configurar", 14, INK);
        config.setPadding(dp(4), dp(10), dp(4), dp(10));
        config.setOnClickListener(new View.OnClickListener() {
            public void onClick(View v) { settings(); }
        });
        footer.addView(config);

        root.addView(footer);
        setContentView(root);

        if (prefs.host().isEmpty()) {
            status.setText("configure o Mac para atualizar");
        }
    }

    @Override
    protected void onNewIntent(Intent it) {
        super.onNewIntent(it);
        setIntent(it);
        applyIntent(it);
    }

    private void applyIntent(Intent it) {
        if (it == null) return;
        String host = it.getStringExtra("host");
        if (host != null && !host.isEmpty()) {
            prefs.save(host, it.getIntExtra("port", 7788), it.getStringExtra("token"));
        }
    }

    // -------------------------------------------------------------- modos

    private void openAteliet() {
        Intent i = new Intent();
        i.setClassName("ai.anima.ateliet", "ai.anima.ateliet.MainActivity");
        if (!prefs.host().isEmpty()) {
            i.putExtra("host", prefs.host());
            i.putExtra("port", prefs.port());
            i.putExtra("token", prefs.token());
        }
        try {
            startActivity(i);
        } catch (ActivityNotFoundException e) {
            toast("o ateliet mobile não está instalado");
        }
    }

    // ---------------------------------------------------------- atualizar

    private void checkUpdate() {
        if (prefs.host().isEmpty()) {
            toast("configure o endereço do Mac primeiro");
            settings();
            return;
        }
        status.setText("verificando…");
        new Thread(new Runnable() {
            public void run() {
                final Map<String, Object> r = Json.obj(Json.parse(Updater.check(MainActivity.this, prefs)));
                runOnUiThread(new Runnable() {
                    public void run() {
                        if (!bool(r.get("ok"))) {
                            status.setText("sem conexão com o Mac");
                            return;
                        }
                        if (!bool(r.get("available"))) {
                            status.setText("já é a " + Json.str(r.get("current"), ""));
                            return;
                        }
                        final String version = Json.str(r.get("version"), "?");
                        status.setText("");
                        new AlertDialog.Builder(MainActivity.this)
                                .setMessage("versão " + version + " disponível. baixar e instalar?")
                                .setPositiveButton("baixar", (d, w) -> install(version))
                                .setNegativeButton("agora não", null)
                                .show();
                    }
                });
            }
        }).start();
    }

    private void install(final String version) {
        status.setText("baixando " + version + "…");
        new Thread(new Runnable() {
            public void run() {
                final Map<String, Object> r = Json.obj(Json.parse(
                        Updater.install(MainActivity.this, prefs, Updater.APK)));
                runOnUiThread(new Runnable() {
                    public void run() {
                        if (bool(r.get("ok"))) status.setText("abrindo o instalador…");
                        else status.setText("falhou: " + Json.str(r.get("error"), "?"));
                    }
                });
            }
        }).start();
    }

    // ------------------------------------------------------- configuração

    private void settings() {
        LinearLayout box = new LinearLayout(this);
        box.setOrientation(LinearLayout.VERTICAL);
        box.setPadding(dp(20), dp(8), dp(20), dp(8));

        final EditText host = field("192.168.0.10", prefs.host(), false);
        final EditText port = field("7788", String.valueOf(prefs.port()), true);
        final EditText token = field("token do vaultd", prefs.token(), false);

        box.addView(label("endereço do Mac"));
        box.addView(host);
        box.addView(label("porta"));
        box.addView(port);
        box.addView(label("token"));
        box.addView(token);

        new AlertDialog.Builder(this)
                .setTitle("o Mac")
                .setView(box)
                .setPositiveButton("salvar", (d, w) -> {
                    int p;
                    try {
                        p = Integer.parseInt(port.getText().toString().trim());
                    } catch (NumberFormatException e) {
                        p = 7788;
                    }
                    prefs.save(host.getText().toString(), p, token.getText().toString());
                    status.setText("");
                    toast("guardado");
                })
                .setNegativeButton("cancelar", null)
                .show();
    }

    // -------------------------------------------------------------- peças

    private View card(String title, String subtitle, boolean enabled, View.OnClickListener click) {
        LinearLayout box = new LinearLayout(this);
        box.setOrientation(LinearLayout.VERTICAL);
        box.setPadding(dp(22), dp(20), dp(22), dp(20));

        GradientDrawable bg = new GradientDrawable();
        bg.setColor(Color.parseColor(PAPER));
        bg.setCornerRadius(dp(18));
        bg.setStroke(dp(1), Color.parseColor(enabled ? HAIR : "#EAE7DE"));
        box.setBackground(bg);
        box.setAlpha(enabled ? 1f : 0.55f);
        box.setOnClickListener(click);

        box.addView(serif(title, 26, INK));

        TextView s = sans(subtitle, 13, MUTED);
        LinearLayout.LayoutParams slp = lp(-2, -2);
        slp.topMargin = dp(4);
        box.addView(s, slp);

        if (enabled) {
            View dot = new View(this);
            GradientDrawable d = new GradientDrawable();
            d.setColor(Color.parseColor(BLUE));
            d.setCornerRadius(dp(4));
            LinearLayout.LayoutParams dlp = lp(dp(8), dp(8));
            dlp.topMargin = dp(14);
            dot.setBackground(d);
            box.addView(dot, dlp);
        }

        return box;
    }

    private EditText field(String hint, String value, boolean number) {
        EditText e = new EditText(this);
        e.setHint(hint);
        e.setText(value);
        e.setTextSize(TypedValue.COMPLEX_UNIT_SP, 15);
        e.setInputType(number
                ? InputType.TYPE_CLASS_NUMBER
                : InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_URI);
        e.setSingleLine(true);
        return e;
    }

    private TextView label(String s) {
        TextView t = sans(s, 11, MUTED);
        t.setLetterSpacing(0.09f);
        LinearLayout.LayoutParams p = lp(-2, -2);
        p.topMargin = dp(12);
        t.setLayoutParams(p);
        return t;
    }

    private TextView serif(String s, int size, String color) {
        TextView t = new TextView(this);
        t.setText(s);
        t.setTextSize(TypedValue.COMPLEX_UNIT_SP, size);
        t.setTextColor(Color.parseColor(color));
        t.setTypeface(Typeface.SERIF, Typeface.NORMAL);
        return t;
    }

    private TextView sans(String s, int size, String color) {
        TextView t = new TextView(this);
        t.setText(s);
        t.setTextSize(TypedValue.COMPLEX_UNIT_SP, size);
        t.setTextColor(Color.parseColor(color));
        return t;
    }

    private View space(int d) {
        View v = new View(this);
        v.setLayoutParams(lp(-1, dp(d)));
        return v;
    }

    private View weight() {
        View v = new View(this);
        v.setLayoutParams(new LinearLayout.LayoutParams(1, 1, 1f));
        return v;
    }

    private LinearLayout.LayoutParams lp(int w, int h) {
        return new LinearLayout.LayoutParams(w, h);
    }

    private int dp(int v) {
        return (int) (v * getResources().getDisplayMetrics().density + 0.5f);
    }

    private void toast(String s) {
        Toast.makeText(this, s, Toast.LENGTH_SHORT).show();
    }

    private static boolean bool(Object o) {
        return o instanceof Boolean && (Boolean) o;
    }
}
