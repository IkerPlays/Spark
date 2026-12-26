package io.github.ikerplays.spark;

import android.Manifest;
import android.app.NativeActivity;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.net.Uri;
import android.os.Build;
import android.os.Environment;
import android.provider.DocumentsContract;
import android.provider.Settings;

/**
 * The native activity plus what only Java can do: open the system file picker
 * and receive its answer. The Rust side calls {@link #pick} and then polls
 * {@link #takePicked}.
 */
public class SparkActivity extends NativeActivity {
    private static final int PICK = 1;
    private static final int STORAGE = 2;

    private volatile String picked;

    /** Opens the picker for a folder, or for a file when {@code file} is true. */
    public void pick(final boolean file) {
        runOnUiThread(() -> {
            try {
                if (!hasStorageAccess()) {
                    askForStorageAccess();
                    picked = "permission:";
                    return;
                }
                Intent intent;
                if (file) {
                    intent = new Intent(Intent.ACTION_OPEN_DOCUMENT);
                    intent.addCategory(Intent.CATEGORY_OPENABLE);
                    intent.setType("*/*");
                } else {
                    intent = new Intent(Intent.ACTION_OPEN_DOCUMENT_TREE);
                }
                startActivityForResult(intent, PICK);
            } catch (RuntimeException e) {
                picked = "unsupported:";
            }
        });
    }

    /** The latest answer, once: "path:…", "cancel:", "permission:" or "unsupported:". */
    public String takePicked() {
        String result = picked;
        picked = null;
        return result;
    }

    private boolean hasStorageAccess() {
        if (Build.VERSION.SDK_INT >= 30) {
            return Environment.isExternalStorageManager();
        }
        return checkSelfPermission(Manifest.permission.WRITE_EXTERNAL_STORAGE)
                == PackageManager.PERMISSION_GRANTED;
    }

    private void askForStorageAccess() {
        if (Build.VERSION.SDK_INT >= 30) {
            try {
                startActivity(new Intent(
                        Settings.ACTION_MANAGE_APP_ALL_FILES_ACCESS_PERMISSION,
                        Uri.parse("package:" + getPackageName())));
            } catch (RuntimeException e) {
                startActivity(new Intent(Settings.ACTION_MANAGE_ALL_FILES_ACCESS_PERMISSION));
            }
        } else {
            requestPermissions(
                    new String[] {Manifest.permission.WRITE_EXTERNAL_STORAGE}, STORAGE);
        }
    }

    @Override
    protected void onActivityResult(int request, int result, Intent data) {
        super.onActivityResult(request, result, data);
        if (request != PICK) {
            return;
        }
        if (result != RESULT_OK || data == null || data.getData() == null) {
            picked = "cancel:";
            return;
        }
        String path = toPath(data.getData());
        picked = path == null ? "unsupported:" : "path:" + path;
    }

    /** Turns a picker address into a file path, if it is on the device. */
    private static String toPath(Uri uri) {
        String id;
        try {
            id = DocumentsContract.isDocumentUri(null, uri)
                    ? DocumentsContract.getDocumentId(uri)
                    : DocumentsContract.getTreeDocumentId(uri);
        } catch (RuntimeException e) {
            id = null;
        }
        if (id == null) {
            return null;
        }
        if (id.startsWith("raw:")) {
            return id.substring(4);
        }
        if (!"com.android.externalstorage.documents".equals(uri.getAuthority())) {
            return null;
        }
        int colon = id.indexOf(':');
        if (colon < 0) {
            return null;
        }
        String volume = id.substring(0, colon);
        String relative = id.substring(colon + 1);
        String root = "primary".equals(volume)
                ? Environment.getExternalStorageDirectory().getAbsolutePath()
                : "/storage/" + volume;
        return relative.isEmpty() ? root : root + "/" + relative;
    }
}
