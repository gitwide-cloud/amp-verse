package cloud.gitwide.ampverse;

import android.content.Context;
import android.graphics.*;
import android.os.SystemClock;
import android.provider.Settings;
import android.view.View;

/**
 * TV "album art": a turntable whose record shows the song's cover through the vinyl.
 * The record spins at 33 rpm while playing; the tonearm follows song progress
 * (outer groove at 0%, label at 100%). With system animations off it stays still.
 */
final class TurntableView extends View {
    private static final float ARM_START = 15f, ARM_SWEEP = 18f, RPM = 33.333f;
    private final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint art = new Paint(Paint.ANTI_ALIAS_FLAG | Paint.FILTER_BITMAP_FLAG);
    private final Matrix shaderMatrix = new Matrix();
    private Bitmap cover;
    private byte[] coverBytes;
    private int accent = 0xffffd229;
    private boolean playing;
    private float progress, armAngle = ARM_START, rotation;
    private long lastFrame;

    TurntableView(Context context) {
        super(context);
        setContentDescription("Turntable");
        setImportantForAccessibility(IMPORTANT_FOR_ACCESSIBILITY_NO);
    }

    void setAccent(int color) { accent = color; invalidate(); }

    /** Cover image bytes from MediaMetadata.artworkData; null shows plain black vinyl. */
    void setArtwork(byte[] bytes) {
        if (java.util.Arrays.equals(bytes, coverBytes)) return;
        coverBytes = bytes;
        cover = null;
        if (bytes != null) {
            BitmapFactory.Options bounds = new BitmapFactory.Options();
            bounds.inJustDecodeBounds = true;
            BitmapFactory.decodeByteArray(bytes, 0, bytes.length, bounds);
            BitmapFactory.Options options = new BitmapFactory.Options();
            int side = Math.max(bounds.outWidth, bounds.outHeight);
            while (side / options.inSampleSize > 1024) options.inSampleSize *= 2;
            cover = BitmapFactory.decodeByteArray(bytes, 0, bytes.length, options);
        }
        art.setShader(cover == null ? null : new BitmapShader(cover, Shader.TileMode.CLAMP, Shader.TileMode.CLAMP));
        invalidate();
    }

    /** progress 0..1 of the current song; playing controls the spin. */
    void setState(float progress, boolean playing) {
        float next = Float.isNaN(progress) ? 0 : Math.max(0, Math.min(1, progress));
        boolean changed = next != this.progress || playing != this.playing;
        this.progress = next;
        this.playing = playing;
        if (!animations()) armAngle = target();
        if (changed) invalidate();
    }

    private float target() { return ARM_START + ARM_SWEEP * progress; }

    private boolean animations() {
        return Settings.Global.getFloat(getContext().getContentResolver(), Settings.Global.ANIMATOR_DURATION_SCALE, 1f) > 0f;
    }

    @Override protected void onMeasure(int w, int h) {
        int size = Math.min(MeasureSpec.getSize(w), MeasureSpec.getSize(h));
        if (MeasureSpec.getMode(h) == MeasureSpec.UNSPECIFIED) size = MeasureSpec.getSize(w);
        setMeasuredDimension(size, size);
    }

    @Override protected void onDraw(Canvas canvas) {
        super.onDraw(canvas);
        float s = getWidth();
        long now = SystemClock.uptimeMillis();
        float dt = lastFrame == 0 ? 0 : Math.min(100, now - lastFrame) / 1000f;
        lastFrame = now;
        boolean animate = animations();
        if (animate && playing) rotation = (rotation + dt * RPM * 6f) % 360f;
        float goal = target();
        // Ease the arm: slides 1 s while playing; a song change eases back over about 0.5 s.
        armAngle = animate ? armAngle + (goal - armAngle) * Math.min(1, dt * (goal < armAngle ? 6f : 2f)) : goal;

        // Plinth
        paint.setStyle(Paint.Style.FILL);
        paint.setColor(0xff1a2230);
        canvas.drawRoundRect(0, 0, s, s, s * .06f, s * .06f, paint);
        paint.setStyle(Paint.Style.STROKE);
        paint.setStrokeWidth(Math.max(2, s * .006f));
        paint.setColor(0xff263042);
        canvas.drawRoundRect(1, 1, s - 1, s - 1, s * .06f, s * .06f, paint);

        float cx = s * .45f, cy = s * .47f, radius = s * .38f;
        paint.setStyle(Paint.Style.FILL);
        paint.setColor(0xff262f3d);
        canvas.drawCircle(cx, cy, radius * 1.05f, paint);

        canvas.save();
        canvas.rotate(rotation, cx, cy);
        // Record: cover cropped to a circle, or black vinyl.
        paint.setColor(0xff101114);
        canvas.drawCircle(cx, cy, radius, paint);
        if (cover != null) {
            float scale = 2 * radius / Math.min(cover.getWidth(), cover.getHeight());
            shaderMatrix.setScale(scale, scale);
            shaderMatrix.postTranslate(cx - cover.getWidth() * scale / 2, cy - cover.getHeight() * scale / 2);
            art.getShader().setLocalMatrix(shaderMatrix);
            canvas.drawCircle(cx, cy, radius, art);
        }
        // Grooves at 40% black so the art reads as vinyl.
        paint.setStyle(Paint.Style.STROKE);
        paint.setStrokeWidth(Math.max(1, s * .0035f));
        paint.setColor(0x66000000);
        for (float r = radius * .36f; r < radius; r += Math.max(3, s * .009f)) canvas.drawCircle(cx, cy, r, paint);
        paint.setStrokeWidth(Math.max(3, s * .014f));
        paint.setColor(0xff101114);
        canvas.drawCircle(cx, cy, radius - paint.getStrokeWidth() / 2, paint);
        // Light streak, so the spin is visible on plain vinyl.
        paint.setStyle(Paint.Style.FILL);
        paint.setShader(new SweepGradient(cx, cy, new int[]{0, 0x1cffffff, 0, 0, 0x14ffffff, 0}, new float[]{0f, .08f, .17f, .55f, .62f, .7f}));
        canvas.drawCircle(cx, cy, radius, paint);
        paint.setShader(null);
        // Label and spindle.
        paint.setColor(accent);
        canvas.drawCircle(cx, cy, radius * .34f, paint);
        paint.setColor(0xff06121a);
        paint.setTextAlign(Paint.Align.CENTER);
        paint.setTypeface(Typeface.DEFAULT_BOLD);
        paint.setTextSize(s * .045f);
        canvas.drawText("ϟ AMP", cx, cy - radius * .1f, paint);
        paint.setColor(0xff0b0e13);
        canvas.drawCircle(cx, cy, radius * .035f, paint);
        canvas.restore();

        // Tonearm: pivot at the top right, rotates toward the label as the song plays.
        float px = s * .87f, py = s * .13f;
        paint.setColor(0xff3a4556);
        canvas.drawCircle(px, py, s * .06f, paint);
        canvas.save();
        canvas.rotate(armAngle, px, py);
        paint.setColor(0xffc3cad5);
        float arm = s * .58f, w = s * .03f;
        canvas.drawRoundRect(px - w / 2, py, px + w / 2, py + arm, w / 2, w / 2, paint);
        paint.setColor(0xff8b95a5);
        canvas.drawRoundRect(px - w * 1.4f, py + arm - w * .6f, px + w * 1.4f, py + arm + w * 1.6f, w * .3f, w * .3f, paint);
        canvas.restore();

        // Power light.
        paint.setColor(playing ? 0xff3ddc84 : 0xff505762);
        canvas.drawRoundRect(s * .84f, s * .89f, s * .93f, s * .94f, s * .025f, s * .025f, paint);

        if (animate && (playing || Math.abs(goal - armAngle) > .05f)) postInvalidateOnAnimation();
        else lastFrame = 0;
    }
}
