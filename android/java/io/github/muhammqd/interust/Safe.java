package io.github.muhammqd.interust;

import android.security.keystore.KeyGenParameterSpec;
import android.security.keystore.KeyProperties;

import java.io.IOException;
import java.nio.ByteBuffer;
import java.security.GeneralSecurityException;
import java.security.KeyStore;
import java.security.SecureRandom;
import java.util.Arrays;

import javax.crypto.Cipher;
import javax.crypto.KeyGenerator;
import javax.crypto.SecretKey;
import javax.crypto.spec.GCMParameterSpec;
import javax.crypto.spec.SecretKeySpec;

/**
 * Locks the file with the passwords. The key for it is made and kept by the phone's own key store and never leaves
 * it, so the file is of no use anywhere else. That store is slow with much data: it only locks a second key, which
 * is new each time and locks the rest.
 */
final class Safe {
    private static final String NAME = "passwords", HOW = "AES/GCM/NoPadding";
    private static final int IV = 12, KEY = 32, TAG = 16;

    private Safe() {}

    private static SecretKey key(boolean make) throws GeneralSecurityException, IOException {
        KeyStore s = KeyStore.getInstance("AndroidKeyStore");
        s.load(null);
        SecretKey k = (SecretKey) s.getKey(NAME, null);
        if (k != null || !make) return k;
        KeyGenerator g = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore");
        g.init(new KeyGenParameterSpec.Builder(NAME, KeyProperties.PURPOSE_ENCRYPT | KeyProperties.PURPOSE_DECRYPT)
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .setKeySize(256)
                .build());
        return g.generateKey();
    }

    /** 1, iv, the second key locked by the first, iv, the rest locked by the second. null: it did not work. */
    static byte[] shut(byte[] plain) {
        byte[] second = new byte[KEY], iv2 = new byte[IV];
        try {
            new SecureRandom().nextBytes(second);
            new SecureRandom().nextBytes(iv2);
            Cipher a = Cipher.getInstance(HOW);
            a.init(Cipher.ENCRYPT_MODE, key(true)); // (the store wants to choose the iv itself)
            byte[] iv = a.getIV(), locked = a.doFinal(second);
            Cipher b = Cipher.getInstance(HOW);
            b.init(Cipher.ENCRYPT_MODE, new SecretKeySpec(second, "AES"), new GCMParameterSpec(TAG * 8, iv2));
            byte[] rest = b.doFinal(plain);
            if (iv.length != IV || locked.length != KEY + TAG) return null;
            return ByteBuffer.allocate(1 + IV + locked.length + IV + rest.length).put((byte) 1).put(iv).put(locked).put(iv2).put(rest).array();
        } catch (GeneralSecurityException | IOException | RuntimeException e) {
            return null;
        } finally {
            Arrays.fill(second, (byte) 0);
            Arrays.fill(plain, (byte) 0);
        }
    }

    /** null: it is not from this phone, or damaged. The phone's store sometimes fails for a moment. */
    static byte[] open(byte[] shut) {
        byte[] r = once(shut);
        if (r != null) return r;
        android.os.SystemClock.sleep(60);
        return once(shut);
    }

    private static byte[] once(byte[] shut) {
        byte[] second = null;
        try {
            int from = 1 + IV + KEY + TAG;
            if (shut.length < from + IV + TAG || shut[0] != 1) return null;
            SecretKey k = key(false);
            if (k == null) return null;
            Cipher a = Cipher.getInstance(HOW);
            a.init(Cipher.DECRYPT_MODE, k, new GCMParameterSpec(TAG * 8, shut, 1, IV));
            second = a.doFinal(shut, 1 + IV, KEY + TAG);
            Cipher b = Cipher.getInstance(HOW);
            b.init(Cipher.DECRYPT_MODE, new SecretKeySpec(second, "AES"), new GCMParameterSpec(TAG * 8, shut, from, IV));
            return b.doFinal(shut, from + IV, shut.length - from - IV);
        } catch (GeneralSecurityException | IOException | RuntimeException e) {
            return null;
        } finally {
            if (second != null) Arrays.fill(second, (byte) 0);
        }
    }
}
