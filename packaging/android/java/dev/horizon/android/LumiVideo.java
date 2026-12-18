package dev.horizon.android;

import android.media.Image;
import android.media.MediaCodec;
import android.media.MediaCodecInfo;
import android.media.MediaExtractor;
import android.media.MediaFormat;
import java.nio.ByteBuffer;

/**
 * Plays a short video as the launcher background. The hardware decoder (MediaCodec) turns it
 * into YUV frames; each frame is handed to native code, which converts it to RGBA for a GPU
 * texture. No window or surface is involved, so the launcher's own surface is untouched.
 */
public final class LumiVideo {
    private static final Object LOCK = new Object();
    private static Thread thread;
    private static volatile boolean running;
    private static final long MAX_DURATION_US = 15500000L;

    /** Converts one decoded frame. Returns false when nobody is looking at the launcher. */
    private static native boolean nativeFrame(ByteBuffer y, ByteBuffer u, ByteBuffer v,
            int width, int height, int yStride, int uvStride, int uvPixelStride);

    /** 2 = playing, 3 = failed (with a message); 0 and 1 are reported by Rust itself. */
    private static native void nativeState(int state, String message);

    private LumiVideo() {}

    public static void start(final String path) {
        stop();
        synchronized (LOCK) {
            running = true;
            thread = new Thread(new Runnable() {
                @Override
                public void run() {
                    play(path);
                }
            }, "LumiVideo");
            thread.setDaemon(true);
            thread.start();
        }
    }

    public static void stop() {
        Thread t;
        synchronized (LOCK) {
            running = false;
            t = thread;
            thread = null;
        }
        if (t != null && t != Thread.currentThread()) {
            try {
                t.join(1500);
            } catch (InterruptedException ignored) {
                Thread.currentThread().interrupt();
            }
        }
    }

    private static void play(String path) {
        MediaExtractor extractor = null;
        MediaCodec codec = null;
        try {
            extractor = new MediaExtractor();
            extractor.setDataSource(path);
            int track = -1;
            MediaFormat format = null;
            for (int i = 0; i < extractor.getTrackCount(); i++) {
                MediaFormat candidate = extractor.getTrackFormat(i);
                String mime = candidate.getString(MediaFormat.KEY_MIME);
                if (mime != null && mime.startsWith("video/")) {
                    track = i;
                    format = candidate;
                    break;
                }
            }
            if (track < 0 || format == null) {
                throw new IllegalStateException("File tidak berisi video");
            }
            if (format.containsKey(MediaFormat.KEY_DURATION)
                    && format.getLong(MediaFormat.KEY_DURATION) > MAX_DURATION_US) {
                throw new IllegalStateException("Video lebih dari 15 detik");
            }
            extractor.selectTrack(track);
            codec = MediaCodec.createDecoderByType(format.getString(MediaFormat.KEY_MIME));
            format.setInteger(MediaFormat.KEY_COLOR_FORMAT,
                    MediaCodecInfo.CodecCapabilities.COLOR_FormatYUV420Flexible);
            codec.configure(format, null, null, 0);
            codec.start();

            MediaCodec.BufferInfo info = new MediaCodec.BufferInfo();
            boolean inputDone = false;
            boolean reported = false;
            long loopStartNs = System.nanoTime();
            while (running) {
                if (!inputDone) {
                    int in = codec.dequeueInputBuffer(5000);
                    if (in >= 0) {
                        ByteBuffer buffer = codec.getInputBuffer(in);
                        int size = buffer == null ? -1 : extractor.readSampleData(buffer, 0);
                        if (size < 0) {
                            codec.queueInputBuffer(in, 0, 0, 0,
                                    MediaCodec.BUFFER_FLAG_END_OF_STREAM);
                            inputDone = true;
                        } else {
                            codec.queueInputBuffer(in, 0, size, extractor.getSampleTime(), 0);
                            extractor.advance();
                        }
                    }
                }
                int out = codec.dequeueOutputBuffer(info, 5000);
                if (out < 0) {
                    continue;
                }
                boolean end = (info.flags & MediaCodec.BUFFER_FLAG_END_OF_STREAM) != 0;
                if (info.size > 0) {
                    long dueNs = loopStartNs + info.presentationTimeUs * 1000L;
                    long waitMs = (dueNs - System.nanoTime()) / 1000000L;
                    if (waitMs > 0) {
                        Thread.sleep(Math.min(waitMs, 100L));
                    }
                    // A frame already well behind schedule is dropped to catch up.
                    if (waitMs > -60) {
                        Image image = codec.getOutputImage(out);
                        if (image != null) {
                            try {
                                Image.Plane[] planes = image.getPlanes();
                                boolean watched = nativeFrame(
                                        planes[0].getBuffer(), planes[1].getBuffer(),
                                        planes[2].getBuffer(), image.getWidth(),
                                        image.getHeight(), planes[0].getRowStride(),
                                        planes[1].getRowStride(), planes[1].getPixelStride());
                                if (!reported) {
                                    reported = true;
                                    nativeState(2, "");
                                }
                                if (!watched) {
                                    // Launcher not on screen: decode slowly instead of at full pace.
                                    Thread.sleep(150L);
                                }
                            } finally {
                                image.close();
                            }
                        }
                    }
                }
                codec.releaseOutputBuffer(out, false);
                if (end) {
                    codec.flush();
                    extractor.seekTo(0, MediaExtractor.SEEK_TO_CLOSEST_SYNC);
                    inputDone = false;
                    loopStartNs = System.nanoTime();
                }
            }
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
        } catch (Throwable e) {
            if (running) {
                nativeState(3, String.valueOf(e.getMessage() != null ? e.getMessage() : e));
            }
        } finally {
            try {
                if (codec != null) {
                    codec.stop();
                }
            } catch (Throwable ignored) {
            }
            try {
                if (codec != null) {
                    codec.release();
                }
            } catch (Throwable ignored) {
            }
            try {
                if (extractor != null) {
                    extractor.release();
                }
            } catch (Throwable ignored) {
            }
        }
    }
}
