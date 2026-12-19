package cloud.gitwide.ampverse;

import android.app.Activity;
import android.app.Dialog;
import android.content.DialogInterface;
import android.graphics.Color;
import android.graphics.Typeface;
import android.graphics.drawable.ColorDrawable;
import android.graphics.drawable.GradientDrawable;
import android.view.Gravity;
import android.view.View;
import android.view.Window;
import android.view.WindowManager;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;
import java.util.ArrayList;
import java.util.List;

/**
 * The ☰ menu used across AMP Verse: it slides up over a slightly darkened
 * screen, and a tap outside closes it. Same look as the desktop menu sheet.
 * On a TV it sits in the middle and every row takes remote focus.
 */
public final class MenuSheet {
    public interface OnPick { void pick(DialogInterface dialog, int index); }

    public static final class Item {
        final String label; String hint = ""; boolean divider, danger, enabled = true; String reason = "";
        public Item(String label) { this.label = label; }
        public Item hint(String hint) { this.hint = hint == null ? "" : hint; return this; }
        public Item divider() { divider = true; return this; }
        public Item danger() { danger = true; return this; }
        public Item enabled(boolean enabled, String reason) { this.enabled = enabled; this.reason = reason == null ? "" : reason; return this; }
    }

    static final int PANEL = 0xff10141b, STROKE = 0xff2a3240, INK = 0xfff2f4f7, MUTED = 0xff8a94a3, DANGER = 0xfffca5a5;

    private MenuSheet() {}

    /** Drop-in for an AlertDialog list: the same labels and index callback. */
    public static Dialog list(Activity activity, CharSequence title, CharSequence[] labels, OnPick pick) {
        List<Item> items = new ArrayList<>();
        for (CharSequence label : labels) {
            String text = String.valueOf(label);
            Item item = new Item(text);
            String lower = text.toLowerCase(java.util.Locale.ROOT);
            if (lower.startsWith("delete") || lower.startsWith("remove") || lower.startsWith("discard") || lower.startsWith("uninstall")) item.danger();
            items.add(item);
        }
        return show(activity, String.valueOf(title == null ? "" : title), "", 0, items, pick);
    }

    public static Dialog show(Activity activity, String title, String subtitle, int swatch, List<Item> items, OnPick pick) {
        boolean tv = activity.getPackageManager().hasSystemFeature("android.software.leanback");
        float density = activity.getResources().getDisplayMetrics().density;
        java.util.function.IntUnaryOperator dp = n -> Math.round(n * density);
        Dialog dialog = new Dialog(activity);
        dialog.requestWindowFeature(Window.FEATURE_NO_TITLE);
        dialog.setCanceledOnTouchOutside(true);

        LinearLayout panel = new LinearLayout(activity);
        panel.setOrientation(LinearLayout.VERTICAL);
        panel.setPadding(dp.applyAsInt(14), dp.applyAsInt(14), dp.applyAsInt(14), dp.applyAsInt(10));
        GradientDrawable shape = new GradientDrawable();
        shape.setColor(PANEL);
        shape.setStroke(dp.applyAsInt(1), STROKE);
        float r = dp.applyAsInt(18);
        shape.setCornerRadii(tv ? new float[]{r, r, r, r, r, r, r, r} : new float[]{r, r, r, r, 0, 0, 0, 0});
        panel.setBackground(shape);

        LinearLayout header = new LinearLayout(activity);
        header.setGravity(Gravity.CENTER_VERTICAL);
        header.setPadding(dp.applyAsInt(4), 0, dp.applyAsInt(4), dp.applyAsInt(10));
        if (swatch != 0) {
            View dot = new View(activity);
            GradientDrawable sq = new GradientDrawable();
            sq.setColor(swatch);
            sq.setCornerRadius(dp.applyAsInt(8));
            dot.setBackground(sq);
            LinearLayout.LayoutParams p = new LinearLayout.LayoutParams(dp.applyAsInt(40), dp.applyAsInt(40));
            p.setMargins(0, 0, dp.applyAsInt(12), 0);
            header.addView(dot, p);
        }
        LinearLayout words = new LinearLayout(activity);
        words.setOrientation(LinearLayout.VERTICAL);
        TextView name = text(activity, title, 17, INK);
        name.setTypeface(null, Typeface.BOLD);
        name.setSingleLine(true);
        name.setEllipsize(android.text.TextUtils.TruncateAt.END);
        words.addView(name);
        if (subtitle != null && !subtitle.isEmpty()) {
            TextView sub = text(activity, subtitle, 13, MUTED);
            sub.setSingleLine(true);
            sub.setEllipsize(android.text.TextUtils.TruncateAt.END);
            words.addView(sub);
        }
        header.addView(words, new LinearLayout.LayoutParams(0, -2, 1));
        panel.addView(header);

        LinearLayout rows = new LinearLayout(activity);
        rows.setOrientation(LinearLayout.VERTICAL);
        View first = null;
        for (int i = 0; i < items.size(); i++) {
            Item item = items.get(i);
            if (item.divider && i > 0) {
                View line = new View(activity);
                line.setBackgroundColor(STROKE);
                LinearLayout.LayoutParams p = new LinearLayout.LayoutParams(-1, dp.applyAsInt(1));
                p.setMargins(0, dp.applyAsInt(4), 0, dp.applyAsInt(4));
                rows.addView(line, p);
            }
            LinearLayout row = new LinearLayout(activity);
            row.setGravity(Gravity.CENTER_VERTICAL);
            row.setPadding(dp.applyAsInt(10), 0, dp.applyAsInt(10), 0);
            row.setMinimumHeight(dp.applyAsInt(tv ? 56 : 50));
            TextView label = text(activity, item.label, tv ? 18 : 16, item.danger ? DANGER : INK);
            row.addView(label, new LinearLayout.LayoutParams(0, -2, 1));
            String right = item.enabled ? item.hint : item.reason;
            if (!right.isEmpty()) row.addView(text(activity, right, 13, MUTED));
            row.setAlpha(item.enabled ? 1f : 0.45f);
            row.setFocusable(true);
            row.setClickable(item.enabled);
            row.setBackground(rowBackground(dp.applyAsInt(10)));
            row.setContentDescription(item.label + (right.isEmpty() ? "" : ", " + right));
            final int index = i;
            if (item.enabled) row.setOnClickListener(v -> { dialog.dismiss(); if (pick != null) pick.pick(dialog, index); });
            if (first == null && item.enabled) first = row;
            rows.addView(row, new LinearLayout.LayoutParams(-1, -2));
        }
        ScrollView scroll = new ScrollView(activity);
        scroll.addView(rows);
        panel.addView(scroll, new LinearLayout.LayoutParams(-1, -2));

        dialog.setContentView(panel);
        Window window = dialog.getWindow();
        if (window != null) {
            window.setBackgroundDrawable(new ColorDrawable(Color.TRANSPARENT));
            window.addFlags(WindowManager.LayoutParams.FLAG_DIM_BEHIND);
            window.setDimAmount(0.45f);
            int width = activity.getResources().getDisplayMetrics().widthPixels;
            window.setLayout(tv ? Math.min(width, dp.applyAsInt(520)) : Math.min(width, dp.applyAsInt(560)), -2);
            window.setGravity(tv ? Gravity.CENTER : Gravity.BOTTOM);
            window.setWindowAnimations(android.R.style.Animation_InputMethod);
        }
        if (first != null) { View focus = first; dialog.setOnShowListener(d -> focus.requestFocus()); }
        dialog.show();
        return dialog;
    }

    private static TextView text(Activity activity, String value, int size, int color) {
        TextView view = new TextView(activity);
        view.setText(value);
        view.setTextSize(size);
        view.setTextColor(color);
        return view;
    }

    private static android.graphics.drawable.StateListDrawable rowBackground(int radius) {
        GradientDrawable on = new GradientDrawable();
        on.setColor(0xff1c2230);
        on.setCornerRadius(radius);
        android.graphics.drawable.StateListDrawable states = new android.graphics.drawable.StateListDrawable();
        states.addState(new int[]{android.R.attr.state_pressed}, on);
        states.addState(new int[]{android.R.attr.state_focused}, on);
        states.addState(new int[]{}, new ColorDrawable(Color.TRANSPARENT));
        return states;
    }
}
