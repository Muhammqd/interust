package io.github.muhammqd.interust;

import android.content.Context;
import android.graphics.Bitmap;
import android.graphics.BitmapShader;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.Matrix;
import android.graphics.Paint;
import android.graphics.Path;
import android.graphics.RadialGradient;
import android.graphics.RectF;
import android.graphics.Shader;
import android.graphics.Typeface;
import android.text.TextPaint;
import android.text.TextUtils;
import android.view.MotionEvent;
import android.view.View;

import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.nio.charset.StandardCharsets;

/** Paints what the Rust part says, and tells it about the finger. It lies above the website and is clear there. */
final class Paper extends View {
    interface Finger {
        boolean touch(String kind, float x, float y, long time);
    }

    interface Pictures {
        /** null: there is none of this name (yet) */
        Bitmap get(String name);
    }

    private final float dp;
    private final Finger finger;
    private final Pictures pictures;
    private final Matrix fit = new Matrix();
    private final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG | Paint.DITHER_FLAG);
    private final TextPaint text = new TextPaint(Paint.ANTI_ALIAS_FLAG | Paint.SUBPIXEL_TEXT_FLAG);
    private final Typeface plain = Typeface.create("sans-serif", Typeface.NORMAL);
    private final Typeface bold = Typeface.create("sans-serif-medium", Typeface.NORMAL);
    private final RectF box = new RectF();
    private final Path path = new Path();

    Paper(Context c, float dp, Finger finger, Pictures pictures) {
        super(c);
        this.dp = dp;
        this.finger = finger;
        this.pictures = pictures;
        setFocusable(true);
        setFocusableInTouchMode(true);
    }

    @Override
    public boolean onTouchEvent(MotionEvent e) {
        String kind;
        switch (e.getActionMasked()) {
            case MotionEvent.ACTION_DOWN: kind = "down"; break;
            case MotionEvent.ACTION_MOVE: kind = "move"; break;
            case MotionEvent.ACTION_UP: kind = "up"; break;
            case MotionEvent.ACTION_CANCEL: kind = "cancel"; break;
            default: return true; // a second finger
        }
        return finger.touch(kind, e.getX() / dp, e.getY() / dp, e.getEventTime());
    }

    @Override
    protected void onDraw(Canvas c) {
        paint(c, shown);
    }

    /** what is on the screen, as the Rust part says it */
    private byte[] shown = new byte[0];

    byte[] shown() {
        return shown;
    }

    /** Is it something new? Painting the same once more would only cost the battery. */
    void look() {
        byte[] now = Core.draw();
        if (java.util.Arrays.equals(now, shown)) return;
        shown = now;
        invalidate();
    }

    void paint(Canvas c, byte[] list) {
        ByteBuffer b = ByteBuffer.wrap(list).order(ByteOrder.LITTLE_ENDIAN);
        int whole = c.save();
        c.scale(dp, dp);
        pale = 1;
        depth = 0;
        while (b.hasRemaining()) {
            one(c, b, b.get());
        }
        c.restoreToCount(whole);
    }

    /** how strong the colours are now, and how strong they were before each thing that is still open */
    private float pale = 1;
    private float[] before = new float[32];
    private int depth;

    private void open(Canvas c) {
        c.save();
        if (depth == before.length) before = java.util.Arrays.copyOf(before, depth * 2);
        before[depth++] = pale;
    }

    private int faint(int color) {
        return pale >= 1 ? color : Math.round((color >>> 24) * pale) << 24 | color & 0xffffff;
    }

    private void one(Canvas c, ByteBuffer b, int op) {
        switch (op) {
            case 1: { // a filled box
                rect(b);
                float corner = b.getFloat();
                fill(b.getInt());
                if (corner > 0) c.drawRoundRect(box, corner, corner, paint);
                else c.drawRect(box, paint);
                break;
            }
            case 2: { // its edge
                rect(b);
                float corner = b.getFloat();
                line(b.getFloat(), b.getInt());
                c.drawRoundRect(box, corner, corner, paint);
                break;
            }
            case 3: { // a line of text
                rect(b);
                font(b.getFloat(), b.getInt());
                int how = b.get();
                text.setTypeface((how & 4) != 0 ? bold : plain);
                CharSequence s = TextUtils.ellipsize(string(b), text, Math.max(0, box.width()), TextUtils.TruncateAt.END);
                float x = box.left;
                if ((how & 3) == 1) x += (box.width() - text.measureText(s, 0, s.length())) / 2;
                c.drawText(s, 0, s.length(), x, middle(), text);
                break;
            }
            case 4: { // two words, two colours
                rect(b);
                float size = b.getFloat();
                int c1 = b.getInt();
                String s1 = string(b);
                int c2 = b.getInt();
                String s2 = string(b);
                font(size, c1);
                text.setTypeface(bold);
                float w = text.measureText(s1), x = box.centerX() - (w + text.measureText(s2)) / 2;
                c.drawText(s1, x, middle(), text);
                text.setColor(faint(c2));
                c.drawText(s2, x + w, middle(), text);
                break;
            }
            case 5: { // an icon
                float x = b.getFloat(), y = b.getFloat(), scale = b.getFloat(), line = b.getFloat();
                int color = b.getInt();
                path.rewind();
                for (int n = b.getShort(); n > 0; n--) step(b);
                if (line > 0) line(line, color);
                else fill(color);
                int was = c.save();
                c.translate(x, y);
                c.scale(scale, scale);
                c.drawPath(path, paint);
                c.restoreToCount(was);
                break;
            }
            case 6: { // the ground of the home page, with two soft lights
                rect(b);
                ground[0] = b.getInt();
                for (int i = 1; i < 9; i += 4) {
                    for (int k = 0; k < 3; k++) ground[i + k] = Float.floatToRawIntBits(b.getFloat());
                    ground[i + 3] = b.getInt();
                }
                ground[9] = getWidth();
                ground[10] = getHeight();
                if (!moving || c.isHardwareAccelerated()) {
                    lights(c);
                    break;
                }
                // Without the graphics chip soft light is slow. While something moves in front of it a picture of it will do.
                if (kept == null || !java.util.Arrays.equals(ground, keptOf)) {
                    kept = null;
                    try {
                        kept = Bitmap.createBitmap(Math.max(1, getWidth()), Math.max(1, getHeight()), Bitmap.Config.RGB_565);
                    } catch (OutOfMemoryError e) {
                        lights(c);
                        break;
                    }
                    Canvas k = new Canvas(kept);
                    k.scale(dp, dp);
                    float was = pale;
                    pale = 1;
                    lights(k);
                    pale = was;
                    keptOf = ground.clone();
                }
                c.save();
                c.scale(1 / dp, 1 / dp);
                fill(Color.BLACK); // (only how strong it is counts here)
                c.drawBitmap(kept, 0, 0, paint);
                c.restore();
                break;
            }
            case 7:
                rect(b);
                open(c);
                c.clipRect(box);
                break;
            case 8:
                c.restore();
                pale = before[--depth];
                break;
            case 9: { // text in at most two lines
                rect(b);
                font(b.getFloat(), b.getInt());
                text.setTypeface(plain);
                String s = string(b);
                float high = text.descent() - text.ascent(), y = box.top - text.ascent();
                int n = text.breakText(s, true, box.width(), null);
                if (n < s.length()) {
                    int cut = s.lastIndexOf(' ', n);
                    if (cut <= 0) cut = n;
                    c.drawText(s, 0, cut, box.left, y, text);
                    s = s.substring(cut).trim();
                    y += high * 1.12f;
                }
                CharSequence rest = TextUtils.ellipsize(s, text, box.width(), TextUtils.TruncateAt.END);
                c.drawText(rest, 0, rest.length(), box.left, y, text);
                break;
            }
            case 11: { // a picture that fills its box
                rect(b);
                float corner = b.getFloat(), strong = b.getFloat();
                String name = string(b);
                Bitmap m = pictures.get(name);
                if (m == null) break;
                float s = Math.max(box.width() / m.getWidth(), box.height() / m.getHeight());
                fit.setScale(s, s);
                // of a page the top is what one knows it by
                fit.postTranslate(box.centerX() - m.getWidth() * s / 2, name.startsWith("tab:") ? box.top : box.centerY() - m.getHeight() * s / 2);
                BitmapShader shader = new BitmapShader(m, Shader.TileMode.CLAMP, Shader.TileMode.CLAMP);
                shader.setLocalMatrix(fit);
                fill(Color.argb(Math.round(strong * 255), 0, 0, 0));
                paint.setShader(shader);
                paint.setFilterBitmap(true);
                c.drawRoundRect(box, corner, corner, paint);
                paint.setShader(null);
                break;
            }
            case 12: // all that follows is moved
                open(c);
                c.translate(b.getFloat(), b.getFloat());
                break;
            case 13: { // larger or smaller, seen from a point
                float by = b.getFloat(), x = b.getFloat(), y = b.getFloat();
                open(c);
                // (without the graphics chip every letter would have to be made anew for each size)
                if (c.isHardwareAccelerated()) c.scale(by, by, x, y);
                break;
            }
            case 14: // paler, each thing by itself: no large picture is needed in between
                open(c);
                pale *= b.getFloat();
                break;
            default:
                throw new IllegalStateException("op " + op);
        }
    }

    private final int[] ground = new int[11];
    private int[] keptOf;
    private Bitmap kept;
    private boolean moving;

    /** Something moves, or it is still again. */
    void moves(boolean on) {
        moving = on;
        if (!on) kept = null;
    }

    private void lights(Canvas c) {
        fill(ground[0]);
        c.drawRect(box, paint);
        for (int i = 1; i < 9; i += 4) {
            float x = Float.intBitsToFloat(ground[i]), y = Float.intBitsToFloat(ground[i + 1]), far = Math.max(1, Float.intBitsToFloat(ground[i + 2]));
            int color = ground[i + 3];
            fill(Color.BLACK);
            paint.setShader(new RadialGradient(x, y, far, color, color & 0xffffff, Shader.TileMode.CLAMP));
            c.drawCircle(x, y, far, paint);
            paint.setShader(null);
        }
    }

    private void step(ByteBuffer b) {
        switch (b.get()) {
            case 'M': path.moveTo(b.getFloat(), b.getFloat()); break;
            case 'L': path.lineTo(b.getFloat(), b.getFloat()); break;
            case 'C': path.cubicTo(b.getFloat(), b.getFloat(), b.getFloat(), b.getFloat(), b.getFloat(), b.getFloat()); break;
            default: path.close();
        }
    }

    private void rect(ByteBuffer b) {
        float x = b.getFloat(), y = b.getFloat(), w = b.getFloat(), h = b.getFloat();
        box.set(x, y, x + w, y + h);
    }

    private void fill(int color) {
        paint.setStyle(Paint.Style.FILL);
        paint.setColor(faint(color));
    }

    private void line(float width, int color) {
        paint.setStyle(Paint.Style.STROKE);
        paint.setStrokeCap(Paint.Cap.ROUND);
        paint.setStrokeJoin(Paint.Join.ROUND);
        paint.setStrokeWidth(width);
        paint.setColor(faint(color));
    }

    private void font(float size, int color) {
        text.setTextSize(size);
        text.setColor(faint(color));
    }

    private float middle() {
        return box.centerY() - (text.ascent() + text.descent()) / 2;
    }

    private static String string(ByteBuffer b) {
        byte[] s = new byte[b.getShort()];
        b.get(s);
        return new String(s, StandardCharsets.UTF_8);
    }
}
