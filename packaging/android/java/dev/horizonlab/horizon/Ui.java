package com.goonohio.horizoncraftvr;

import android.content.Context;
import android.content.res.ColorStateList;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.LinearGradient;
import android.graphics.Paint;
import android.graphics.Path;
import android.graphics.RadialGradient;
import android.graphics.Rect;
import android.graphics.RectF;
import android.graphics.Shader;
import android.graphics.Typeface;
import android.graphics.drawable.Drawable;
import android.graphics.drawable.GradientDrawable;
import android.graphics.drawable.RippleDrawable;
import android.graphics.drawable.StateListDrawable;
import android.view.Gravity;
import android.view.View;
import android.widget.Button;
import android.widget.FrameLayout;
import android.widget.LinearLayout;
import android.widget.TextView;
import java.util.Locale;

/**
 * Shared look of HorizonCraft VR's setup and launcher screens: a dark, modern theme with one
 * green accent, rounded cards and buttons, line icons and a night landscape, all drawn as
 * vectors at the panel's full resolution (no scaled-up bitmaps, so it stays sharp in the
 * headset). Everything is drawn here: no game art.
 */
final class Ui {
    static int BG = Color.rgb(13, 16, 22);
    /** Cards and panels, a little see-through over the landscape. */
    static int CARD = Color.argb(236, 22, 27, 35);
    /** Fields, secondary buttons, the selected menu entry. */
    static int STONE = Color.rgb(33, 40, 51);
    /** Outlines. */
    static int EDGE = Color.rgb(48, 58, 72);
    /** Accent colours are selected in the Quest launcher and persisted. */
    static int BLUE = Color.rgb(45, 130, 245);
    static int BLUE_DARK = Color.rgb(25, 85, 180);
    static int GREEN = BLUE;
    static int GREEN_DARK = BLUE_DARK;
    static int TEXT = Color.rgb(236, 240, 245);
    static int MUTED = Color.rgb(146, 156, 170);
    static int THEME = 0;
    private static Bitmap customWallpaper;

    /** Load the launcher's saved appearance before creating any views. */
    static void applyTheme(Context c) {
        android.content.SharedPreferences prefs = c.getSharedPreferences("horizon_launcher", Context.MODE_PRIVATE);
        THEME = prefs.getInt("theme", 0);
        customWallpaper = null;
        String wallpaperPath = prefs.getString("wallpaper_path", "");
        if (wallpaperPath != null && !wallpaperPath.isEmpty()) {
            try {
                BitmapFactory.Options bounds = new BitmapFactory.Options();
                bounds.inJustDecodeBounds = true;
                BitmapFactory.decodeFile(wallpaperPath, bounds);
                int sample = 1;
                while (bounds.outWidth / sample > 2048 || bounds.outHeight / sample > 2048) sample *= 2;
                BitmapFactory.Options opts = new BitmapFactory.Options();
                opts.inSampleSize = sample;
                customWallpaper = BitmapFactory.decodeFile(wallpaperPath, opts);
            } catch (Exception ignored) { customWallpaper = null; }
        }
        int accent;
        int dark;
        switch (THEME) {
            case 1: accent = Color.rgb(164, 105, 255); dark = Color.rgb(105, 55, 190); break;
            case 2: accent = Color.rgb(255, 105, 174); dark = Color.rgb(190, 55, 120); break;
            case 3: accent = Color.rgb(55, 205, 145); dark = Color.rgb(25, 135, 95); break;
            case 4: accent = Color.rgb(190, 125, 255); dark = Color.rgb(105, 55, 185); break;
            case 5: accent = Color.rgb(55, 205, 220); dark = Color.rgb(20, 125, 155); break;
            case 6: accent = Color.rgb(112, 224, 235); dark = Color.rgb(45, 150, 175); break;
            default: accent = Color.rgb(45, 130, 245); dark = Color.rgb(25, 85, 180); THEME = 0; break;
        }
        BLUE = GREEN = accent;
        BLUE_DARK = GREEN_DARK = dark;
        if (THEME == 6) {
            BG = Color.rgb(151, 224, 239);
            CARD = Color.argb(190, 231, 249, 255);
            STONE = Color.argb(178, 255, 255, 255);
            EDGE = Color.argb(225, 255, 255, 255);
            TEXT = Color.rgb(20, 54, 76);
            MUTED = Color.rgb(65, 112, 133);
        } else {
            BG = Color.rgb(13, 16, 22);
            CARD = Color.argb(236, 22, 27, 35);
            STONE = Color.rgb(33, 40, 51);
            EDGE = Color.rgb(48, 58, 72);
            TEXT = Color.rgb(236, 240, 245);
            MUTED = Color.rgb(146, 156, 170);
        }
    }
    static final int WARN = Color.rgb(242, 184, 64);
    static final int SHADOW = Color.rgb(0, 0, 0);

    private Ui() {}

    static boolean ru() {
        return "ru".equals(Locale.getDefault().getLanguage());
    }

    static String t(String ru, String en) {
        return ru() ? ru : en;
    }

    static int dp(Context c, float v) {
        return (int) (v * c.getResources().getDisplayMetrics().density + 0.5f);
    }

    static int shade(int color, float by) {
        return Color.argb(Color.alpha(color),
                Math.max(0, Math.min(255, (int) (Color.red(color) * by))),
                Math.max(0, Math.min(255, (int) (Color.green(color) * by))),
                Math.max(0, Math.min(255, (int) (Color.blue(color) * by))));
    }

    static int alpha(int color, int a) {
        return Color.argb(a, Color.red(color), Color.green(color), Color.blue(color));
    }

    /** A rounded panel: `fill`, an outline when `stroke` is not 0, corners of `radius` dp. */
    static Drawable rounded(Context c, int fill, int stroke, float radius) {
        GradientDrawable d = new GradientDrawable();
        if (THEME == 6) {
            int a = Math.min(245, Color.alpha(fill) + 24);
            d.setOrientation(GradientDrawable.Orientation.TOP_BOTTOM);
            d.setColors(new int[] {
                    Color.argb(a, 255, 255, 255),
                    Color.argb(Math.max(105, a - 55), 225, 247, 255)
            });
            d.setCornerRadius(dp(c, radius));
            d.setStroke(Math.max(1, dp(c, 1.4f)), Color.argb(235, 255, 255, 255));
        } else {
            d.setColor(fill);
            d.setCornerRadius(dp(c, radius));
            if (stroke != 0) d.setStroke(Math.max(1, dp(c, 1)), stroke);
        }
        return d;
    }

    /** A pressable background: `fill` with a ripple, lighter under the pointer. */
    static Drawable pressable(Context c, int fill, int stroke, float radius) {
        if (THEME == 6) {
            fill = Color.argb(178, 255, 255, 255);
            stroke = Color.argb(245, 255, 255, 255);
        }
        StateListDrawable states = new StateListDrawable();
        states.addState(new int[] {-android.R.attr.state_enabled}, rounded(c, shade(fill, 0.6f), stroke == 0 ? 0 : shade(stroke, 0.7f), radius));
        states.addState(new int[] {android.R.attr.state_hovered}, rounded(c, shade(fill, 1.25f), stroke == 0 ? 0 : TEXT, radius));
        states.addState(new int[] {android.R.attr.state_focused}, rounded(c, shade(fill, 1.2f), stroke == 0 ? 0 : TEXT, radius));
        states.addState(new int[] {}, rounded(c, fill, stroke, radius));
        return new RippleDrawable(ColorStateList.valueOf(Color.argb(60, 255, 255, 255)), states, rounded(c, Color.WHITE, 0, radius));
    }

    /**
     * The night landscape behind the launcher, drawn at whatever size it is shown: a deep
     * blue sky with a blue glow at the horizon, stars, and three ranges of stepped, blocky
     * hills fading into the distance.
     */
    static Drawable sunset(Context c) {
        return new Drawable() {
            private final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG);
            private final Path path = new Path();

            @Override
            public void draw(Canvas canvas) {
                Rect b = getBounds();
                float w = b.width(), h = b.height();
                if (w <= 0 || h <= 0) return;
                canvas.save();
                canvas.translate(b.left, b.top);
                int top = THEME == 4 ? Color.rgb(8, 4, 28) : THEME == 5 ? Color.rgb(3, 25, 43) : THEME == 6 ? Color.rgb(91, 180, 221) : Color.rgb(8, 11, 22);
                int middle = THEME == 4 ? Color.rgb(34, 12, 67) : THEME == 5 ? Color.rgb(5, 67, 86) : THEME == 6 ? Color.rgb(132, 218, 235) : Color.rgb(14, 24, 44);
                int horizon = THEME == 4 ? Color.rgb(66, 30, 105) : THEME == 5 ? Color.rgb(9, 112, 125) : THEME == 6 ? Color.rgb(205, 248, 249) : Color.rgb(22, 52, 58);
                if (customWallpaper != null && !customWallpaper.isRecycled()) {
                    float scale = Math.max(w / customWallpaper.getWidth(), h / customWallpaper.getHeight());
                    float dw = customWallpaper.getWidth() * scale, dh = customWallpaper.getHeight() * scale;
                    RectF dst = new RectF((w - dw) * 0.5f, (h - dh) * 0.5f,
                            (w + dw) * 0.5f, (h + dh) * 0.5f);
                    canvas.drawBitmap(customWallpaper, null, dst, paint);
                    paint.setShader(new LinearGradient(0, 0, 0, h,
                            new int[] {Color.argb(45, 4, 24, 40), Color.argb(95, 5, 40, 60), Color.argb(155, 4, 24, 40)},
                            new float[] {0f, 0.58f, 1f}, Shader.TileMode.CLAMP));
                    canvas.drawRect(0, 0, w, h, paint);
                    paint.setShader(null);
                } else {
                    paint.setShader(new LinearGradient(0, 0, 0, h,
                            new int[] {top, middle, horizon},
                            new float[] {0f, 0.55f, 1f}, Shader.TileMode.CLAMP));
                    canvas.drawRect(0, 0, w, h, paint);
                }
                // The glow over the hills.
                int glow = THEME == 4 ? Color.rgb(145, 55, 255) : THEME == 5 ? Color.rgb(20, 190, 205) : THEME == 6 ? Color.rgb(175, 255, 255) : BLUE;
                paint.setShader(new RadialGradient(w * 0.68f, h * 0.78f, Math.max(w, h) * 0.55f,
                        Color.argb(115, Color.red(glow), Color.green(glow), Color.blue(glow)),
                        Color.argb(0, Color.red(glow), Color.green(glow), Color.blue(glow)), Shader.TileMode.CLAMP));
                canvas.drawRect(0, 0, w, h, paint);
                paint.setShader(null);
                java.util.Random random = new java.util.Random(26);
                for (int i = 0; i < 140; i++) {
                    float x = random.nextFloat() * w, y = random.nextFloat() * h * 0.6f;
                    float r = (random.nextInt(5) == 0 ? 1.6f : 0.9f) * c.getResources().getDisplayMetrics().density;
                    paint.setColor(Color.argb(90 + random.nextInt(140), 255, 255, 255));
                    canvas.drawCircle(x, y, r, paint);
                }
                // Galaxy has a soft violet nebula; Ocean has drifting bubbles instead of a moon.
                float moon = h * 0.07f;
                if (THEME == 5) {
                    for (int i = 0; i < 24; i++) {
                        float x = (i * 73f % 997f) / 997f * w;
                        float y = (i * 47f % 431f) / 431f * h * 0.72f;
                        float radius = (3f + (i % 4) * 2f) * c.getResources().getDisplayMetrics().density;
                        paint.setColor(Color.argb(45 + (i % 4) * 18, 115, 235, 240));
                        paint.setStyle(Paint.Style.STROKE);
                        paint.setStrokeWidth(Math.max(1f, radius * 0.12f));
                        canvas.drawCircle(x, y, radius, paint);
                    }
                    paint.setStyle(Paint.Style.FILL);
                } else {
                    int moonColor = THEME == 4 ? Color.rgb(221, 194, 255) : Color.rgb(226, 236, 242);
                    paint.setColor(Color.argb(42, Color.red(moonColor), Color.green(moonColor), Color.blue(moonColor)));
                    canvas.drawCircle(w * 0.2f, h * 0.22f, moon * 1.9f, paint);
                    paint.setColor(moonColor);
                    canvas.drawCircle(w * 0.2f, h * 0.22f, moon, paint);
                }
                // Stepped landscape silhouettes.
                int[] colors = THEME == 4
                        ? new int[] {Color.rgb(38, 20, 70), Color.rgb(23, 13, 48), Color.rgb(10, 7, 25)}
                        : THEME == 5
                        ? new int[] {Color.rgb(8, 65, 83), Color.rgb(5, 43, 62), Color.rgb(3, 24, 40)}
                        : THEME == 6
                        ? new int[] {Color.rgb(100, 190, 205), Color.rgb(61, 151, 181), Color.rgb(38, 115, 153)}
                        : new int[] {Color.rgb(20, 40, 52), Color.rgb(14, 28, 36), Color.rgb(9, 16, 22)};
                float[] base = {0.70f, 0.80f, 0.90f};
                float step = Math.max(8f, w / 48f);
                for (int layer = 0; layer < 3; layer++) {
                    java.util.Random hills = new java.util.Random(11 + layer * 7);
                    path.reset();
                    path.moveTo(0, h);
                    float y = h * base[layer];
                    for (float x = 0; x < w + step; x += step) {
                        y = Math.max(h * (base[layer] - 0.1f), Math.min(h * (base[layer] + 0.05f), y + (hills.nextInt(3) - 1) * step * 0.5f));
                        path.lineTo(x, y);
                        path.lineTo(x + step, y);
                    }
                    path.lineTo(w, h);
                    path.close();
                    paint.setColor(colors[layer]);
                    canvas.drawPath(path, paint);
                }
                canvas.restore();
            }

            @Override public void setAlpha(int alpha) {}
            @Override public void setColorFilter(android.graphics.ColorFilter f) {}
            @Override public int getOpacity() { return android.graphics.PixelFormat.OPAQUE; }
        };
    }

    /** The launcher's line icons, drawn at any size. */
    enum Glyph { HOME, SKIN, SETTINGS, CONTROLS, ACCOUNT, UPDATES, MODS, PLAY }

    /** A line icon `size` dp across, in `color`. */
    static Drawable icon(Context c, final Glyph glyph, final int color, float size) {
        final int px = dp(c, size);
        Drawable d = new Drawable() {
            @Override
            public void draw(Canvas canvas) {
                Paint p = new Paint(Paint.ANTI_ALIAS_FLAG);
                p.setColor(color);
                p.setStyle(Paint.Style.STROKE);
                p.setStrokeCap(Paint.Cap.ROUND);
                p.setStrokeJoin(Paint.Join.ROUND);
                Rect b = getBounds();
                float u = b.width() / 24f;
                canvas.save();
                canvas.translate(b.left, b.top);
                p.setStrokeWidth(2f * u);
                Path path = new Path();
                switch (glyph) {
                    case HOME:
                        path.moveTo(3 * u, 11 * u);
                        path.lineTo(12 * u, 3.5f * u);
                        path.lineTo(21 * u, 11 * u);
                        path.moveTo(5.5f * u, 9.5f * u);
                        path.lineTo(5.5f * u, 20 * u);
                        path.lineTo(18.5f * u, 20 * u);
                        path.lineTo(18.5f * u, 9.5f * u);
                        path.moveTo(10 * u, 20 * u);
                        path.lineTo(10 * u, 14 * u);
                        path.lineTo(14 * u, 14 * u);
                        path.lineTo(14 * u, 20 * u);
                        break;
                    case SKIN:
                        // A coat hanger.
                        path.moveTo(12 * u, 10 * u);
                        path.lineTo(12 * u, 8.5f * u);
                        path.arcTo(new RectF(9.5f * u, 3 * u, 14.5f * u, 8 * u), 90, -270);
                        path.moveTo(12 * u, 10 * u);
                        path.lineTo(2.5f * u, 18 * u);
                        path.lineTo(21.5f * u, 18 * u);
                        path.close();
                        break;
                    case SETTINGS:
                        // Three sliders.
                        for (int i = 0; i < 3; i++) {
                            float y = (6 + 6 * i) * u, knob = (i == 1 ? 8 : i == 0 ? 15 : 12) * u;
                            path.moveTo(3 * u, y);
                            path.lineTo(knob - 2.5f * u, y);
                            path.moveTo(knob + 2.5f * u, y);
                            path.lineTo(21 * u, y);
                            path.addCircle(knob, y, 2.5f * u, Path.Direction.CW);
                        }
                        break;
                    case CONTROLS:
                        // A Touch controller: the ring and the grip.
                        path.addCircle(12 * u, 8.5f * u, 5.5f * u, Path.Direction.CW);
                        path.addCircle(12 * u, 8.5f * u, 1.6f * u, Path.Direction.CW);
                        path.moveTo(9.5f * u, 13.5f * u);
                        path.lineTo(10 * u, 21 * u);
                        path.lineTo(14 * u, 21 * u);
                        path.lineTo(14.5f * u, 13.5f * u);
                        break;
                    case ACCOUNT:
                        path.addCircle(12 * u, 8 * u, 4 * u, Path.Direction.CW);
                        path.moveTo(4 * u, 21 * u);
                        path.cubicTo(4 * u, 15 * u, 20 * u, 15 * u, 20 * u, 21 * u);
                        break;
                    case UPDATES:
                        path.addArc(new RectF(4 * u, 4 * u, 20 * u, 20 * u), -60, 300);
                        path.moveTo(20.5f * u, 3.5f * u);
                        path.lineTo(20 * u, 8.5f * u);
                        path.lineTo(15 * u, 8 * u);
                        break;
                    case MODS:
                        // A cube.
                        path.moveTo(12 * u, 2.5f * u);
                        path.lineTo(20.5f * u, 7 * u);
                        path.lineTo(20.5f * u, 17 * u);
                        path.lineTo(12 * u, 21.5f * u);
                        path.lineTo(3.5f * u, 17 * u);
                        path.lineTo(3.5f * u, 7 * u);
                        path.close();
                        path.moveTo(3.5f * u, 7 * u);
                        path.lineTo(12 * u, 11.5f * u);
                        path.lineTo(20.5f * u, 7 * u);
                        path.moveTo(12 * u, 11.5f * u);
                        path.lineTo(12 * u, 21.5f * u);
                        break;
                    case PLAY:
                        p.setStyle(Paint.Style.FILL);
                        path.moveTo(7 * u, 4 * u);
                        path.lineTo(20 * u, 12 * u);
                        path.lineTo(7 * u, 20 * u);
                        path.close();
                        break;
                }
                canvas.drawPath(path, p);
                canvas.restore();
            }

            @Override public int getIntrinsicWidth() { return px; }
            @Override public int getIntrinsicHeight() { return px; }
            @Override public void setAlpha(int alpha) {}
            @Override public void setColorFilter(android.graphics.ColorFilter f) {}
            @Override public int getOpacity() { return android.graphics.PixelFormat.TRANSLUCENT; }
        };
        d.setBounds(0, 0, px, px);
        return d;
    }

    /** A full-screen background with a centered card; returns the card to fill. */
    static LinearLayout card(android.app.Activity a) {
        FrameLayout root = new FrameLayout(a);
        root.setBackground(sunset(a));
        android.widget.ScrollView scroll = new android.widget.ScrollView(a);
        scroll.setFillViewport(true);
        FrameLayout center = new FrameLayout(a);
        LinearLayout card = new LinearLayout(a);
        card.setOrientation(LinearLayout.VERTICAL);
        int p = dp(a, 26);
        card.setPadding(p, p, p, p);
        card.setBackground(rounded(a, CARD, EDGE, 20));
        card.setElevation(dp(a, 8));
        FrameLayout.LayoutParams lp = new FrameLayout.LayoutParams(
                Math.min(dp(a, 560), a.getResources().getDisplayMetrics().widthPixels - dp(a, 32)),
                FrameLayout.LayoutParams.WRAP_CONTENT, Gravity.CENTER);
        lp.setMargins(0, dp(a, 16), 0, dp(a, 16));
        center.addView(card, lp);
        scroll.addView(center);
        root.addView(scroll);
        a.setContentView(root);
        return card;
    }

    static TextView text(Context c, String s, float size, int color, boolean bold) {
        TextView t = new TextView(c);
        t.setText(s);
        t.setTextSize(size);
        t.setTextColor(color);
        t.setTypeface(bold ? Typeface.create("sans-serif-medium", Typeface.NORMAL) : Typeface.create("sans-serif", Typeface.NORMAL));
        t.setLineSpacing(0, 1.2f);
        t.setPadding(0, dp(c, 3), 0, dp(c, 3));
        return t;
    }

    static Button button(Context c, String s, boolean primary) {
        Button b = new Button(c);
        b.setText(s);
        b.setAllCaps(false);
        b.setTextSize(primary ? 17 : 15);
        b.setTypeface(Typeface.create("sans-serif-medium", Typeface.NORMAL));
        b.setTextColor(THEME == 6 ? (primary ? Color.rgb(15, 82, 112) : TEXT) : (primary ? Color.WHITE : TEXT));
        b.setBackground(primary ? pressable(c, BLUE, 0, 15) : pressable(c, STONE, EDGE, 15));
        b.setMinHeight(dp(c, primary ? 54 : 46));
        if (THEME == 6) b.setElevation(dp(c, primary ? 5 : 2));
        b.setPadding(dp(c, 16), dp(c, 8), dp(c, 16), dp(c, 8));
        b.setStateListAnimator(null);
        return b;
    }

    static LinearLayout.LayoutParams gap(Context c, int top) {
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT);
        lp.topMargin = dp(c, top);
        return lp;
    }

    /** A section header: a small accent caption over a thin line (empty title: the line only). */
    static void section(LinearLayout card, String title) {
        Context c = card.getContext();
        if (!title.isEmpty()) {
            TextView t = text(c, title.toUpperCase(Locale.getDefault()), 12, BLUE, true);
            t.setLetterSpacing(0.1f);
            LinearLayout.LayoutParams tp = gap(c, card.getChildCount() == 0 ? 0 : 20);
            card.addView(t, tp);
        }
        View line = new View(c);
        line.setBackgroundColor(EDGE);
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, Math.max(1, dp(c, 1)));
        lp.topMargin = dp(c, title.isEmpty() ? 18 : 4);
        lp.bottomMargin = dp(c, 10);
        card.addView(line, lp);
    }

    /** A rounded progress bar, 0..1000. */
    static final class Bar extends View {
        private final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final RectF r = new RectF();
        private int value;

        Bar(Context c) {
            super(c);
            setMinimumHeight(dp(c, 10));
        }

        void set(int permille) {
            value = Math.max(0, Math.min(1000, permille));
            invalidate();
        }

        @Override
        protected void onMeasure(int w, int h) {
            setMeasuredDimension(MeasureSpec.getSize(w), dp(getContext(), 10));
        }

        @Override
        protected void onDraw(Canvas canvas) {
            float radius = getHeight() / 2f;
            paint.setColor(STONE);
            r.set(0, 0, getWidth(), getHeight());
            canvas.drawRoundRect(r, radius, radius, paint);
            if (value > 0) {
                r.set(0, 0, Math.max(getHeight(), getWidth() * value / 1000f), getHeight());
                paint.setColor(BLUE);
                canvas.drawRoundRect(r, radius, radius, paint);
            }
        }
    }
}
