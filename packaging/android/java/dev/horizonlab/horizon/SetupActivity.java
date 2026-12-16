package com.goonohio.horizoncraftvr;

import android.app.Activity;
import android.app.AlertDialog;
import android.content.Context;
import android.content.DialogInterface;
import android.content.Intent;
import android.net.ConnectivityManager;
import android.os.Bundle;
import android.net.Uri;
import android.provider.DocumentsContract;
import android.database.Cursor;
import android.os.Handler;
import android.os.StatFs;
import android.os.SystemClock;
import android.view.View;
import android.view.WindowManager;
import android.widget.Button;
import android.widget.LinearLayout;
import android.widget.TextView;
import java.io.File;
import java.io.FileOutputStream;
import java.io.InputStream;

/**
 * The launcher activity. Starts the game when the resources are ready; otherwise shows the
 * first-run screen that downloads and prepares the game files on the phone (android_setup.rs).
 * The derived pack comes from the build's HORIZON_DERIVED_URL or files/horizon-derived.zip.
 */
public class SetupActivity extends Activity
        implements View.OnClickListener, DialogInterface.OnClickListener, Runnable {
    static {
        System.loadLibrary("horizon");
    }

    static native int nativeReady(String home);
    static native String nativeDefaultUrl();
    static native void nativeStart(String home, String derivedUrl);
    static native String nativeStatus();

    private static final long NEED_BYTES = 1500L * 1024 * 1024;

    private String home;
    private TextView stage, detail, note;
    private Ui.Bar bar;
    private Button button, profile, importDerived;
    private static final int PICK_DERIVED = 41;
    private static final int PICK_RESOURCE_FOLDER = 42;
    private final Handler handler = new Handler();
    private long lastBytes = -1, lastTime;
    private double speed;
    private int failures;
    private String lastError = "";
    private Button copyError;
    private boolean waitingForStorageAccess;

    static String home(Context c) {
        // The original Horizon app can keep its complete game folder in shared storage
        // at /storage/emulated/0/Horizon. If this app has all-files access, use that same
        // folder so worlds, mods, resource packs and downloaded game files are shared
        // automatically instead of asking the player to export/import them.
        if (android.os.Build.VERSION.SDK_INT >= 30
                && android.os.Environment.isExternalStorageManager()) {
            File shared = new File(android.os.Environment.getExternalStorageDirectory(), "Horizon");
            if (shared.isDirectory()) return shared.getAbsolutePath();
        }
        File dir = c.getExternalFilesDir(null);
        if (dir == null) dir = c.getFilesDir();
        dir.mkdirs();
        return dir.getAbsolutePath();
    }

    /** Whether the derived pack can be found (a build URL or the local zip). */
    private boolean haveDerived() {
        return !nativeDefaultUrl().isEmpty() || new File(home, "horizon-derived.zip").isFile();
    }

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        // The app's internal folder, where the setup unpacks its Java runtime
        // (android_setup.rs's internal_dir): Android makes it on its first getFilesDir().
        getFilesDir().mkdirs();
        home = home(this);
        if (nativeReady(home) == 1) {
            launch();
            return;
        }
        LinearLayout card = Ui.card(this);
        TextView logo = Ui.text(this, "HORIZONCRAFT VR", 30, Ui.TEXT, true);
        logo.setLetterSpacing(0.08f);
        logo.setGravity(android.view.Gravity.CENTER_HORIZONTAL);
        card.addView(logo);
        TextView first = Ui.text(this, Ui.t("Первый запуск", "First launch"), 15, Ui.WARN, false);
        first.setGravity(android.view.Gravity.CENTER_HORIZONTAL);
        card.addView(first);
        card.addView(Ui.text(this, Ui.t(
                "Игре нужны файлы Minecraft 26.3: они скачаются автоматически (около 700 МБ, лучше по Wi-Fi), потом HorizonCraft VR подготовит свои данные. Несколько минут, и игра запустится сама.",
                "The game needs the Minecraft 26.3 files: they download by themselves (about 700 MB, Wi-Fi is best), then HorizonCraft VR prepares its data. A few minutes, then the game starts by itself."),
                15, Ui.TEXT, false), Ui.gap(this, 12));
        note = Ui.text(this, "", 14, Ui.WARN, false);
        note.setVisibility(View.GONE);
        card.addView(note, Ui.gap(this, 8));
        button = Ui.button(this, Ui.t("Скачать файлы игры", "Download game files"), true);
        button.setOnClickListener(this);
        card.addView(button, Ui.gap(this, 18));
        importDerived = Ui.button(this, Ui.t("Импортировать данные из Horizon", "Import existing Horizon data"), false);
        importDerived.setOnClickListener(new View.OnClickListener() {
            public void onClick(View v) { chooseDerived(); }
        });
        card.addView(importDerived, Ui.gap(this, 8));
        Button importFolder = Ui.button(this, Ui.t("Импортировать папку готовых файлов", "Import prepared game folder"), false);
        importFolder.setOnClickListener(new View.OnClickListener() {
            public void onClick(View v) { chooseResourceFolder(); }
        });
        card.addView(importFolder, Ui.gap(this, 8));
        Button sharedFolder = Ui.button(this,
                Ui.t("Использовать общую папку Horizon", "Use existing Horizon folder"), false);
        sharedFolder.setOnClickListener(new View.OnClickListener() {
            public void onClick(View v) { requestSharedFolderAccess(); }
        });
        card.addView(sharedFolder, Ui.gap(this, 8));
        bar = new Ui.Bar(this);
        bar.setVisibility(View.GONE);
        card.addView(bar, Ui.gap(this, 18));
        copyError = Ui.button(this, Ui.t("Скопировать текст ошибки", "Copy the error text"), false);
        copyError.setVisibility(View.GONE);
        copyError.setOnClickListener(new View.OnClickListener() {
            public void onClick(View v) {
                android.content.ClipboardManager cm = (android.content.ClipboardManager) getSystemService(CLIPBOARD_SERVICE);
                if (cm != null) cm.setPrimaryClip(android.content.ClipData.newPlainText("error",
                        "Horizon " + version() + " setup: " + lastError));
                copyError.setText(Ui.t("Скопировано ✓", "Copied ✓"));
            }
        });
        card.addView(copyError, Ui.gap(this, 8));
        stage = Ui.text(this, "", 15, Ui.TEXT, true);
        card.addView(stage, Ui.gap(this, 6));
        detail = Ui.text(this, "", 13, Ui.MUTED, false);
        card.addView(detail);
        Ui.section(card, "");
        Button turnip = Ui.button(this, Ui.t("Драйвер Vulkan (экспериментально)", "Vulkan driver (experimental)"), false);
        turnip.setOnClickListener(new View.OnClickListener() {
            public void onClick(View v) {
                startActivity(new Intent(SetupActivity.this, ProfileActivity.class));
            }
        });
        card.addView(turnip, Ui.gap(this, 8));
        profile = Ui.button(this, Ui.t("Профиль: ник и скин", "Profile: name and skin"), false);
        profile.setOnClickListener(this);
        card.addView(profile, Ui.gap(this, 14));
        if (android.os.Build.VERSION.SDK_INT >= 33) {
            requestPermissions(new String[] {"android.permission.POST_NOTIFICATIONS"}, 1);
        }
        if (nativeStatus().contains("\trun\t")) {
            running();
        }
    }

    private void requestSharedFolderAccess() {
        if (android.os.Build.VERSION.SDK_INT < 30) {
            showNote(Ui.t("Общая папка доступна на Android 11 и новее.",
                    "The shared-folder option requires Android 11 or newer."));
            return;
        }
        try {
            waitingForStorageAccess = true;
            Intent intent = new Intent(android.provider.Settings.ACTION_MANAGE_APP_ALL_FILES_ACCESS_PERMISSION);
            intent.setData(Uri.parse("package:" + getPackageName()));
            startActivity(intent);
        } catch (Exception e) {
            waitingForStorageAccess = false;
            showNote(Ui.t("Не удалось открыть настройки доступа: ", "Could not open storage access settings: ") + e.getMessage());
        }
    }

    @Override
    protected void onResume() {
        super.onResume();
        if (waitingForStorageAccess) {
            waitingForStorageAccess = false;
            if (android.os.Build.VERSION.SDK_INT >= 30
                    && android.os.Environment.isExternalStorageManager()) {
                // Recompute home() so native setup and the game both use the shared folder.
                recreate();
            } else {
                showNote(Ui.t("Доступ не предоставлен. Продолжаю использовать папку приложения.",
                        "Access was not granted. The app will keep using its private folder."));
            }
        }
    }

    private void chooseDerived() {
        Intent pick = new Intent(Intent.ACTION_OPEN_DOCUMENT);
        pick.addCategory(Intent.CATEGORY_OPENABLE);
        pick.setType("*/*");
        try {
            startActivityForResult(pick, PICK_DERIVED);
        } catch (Exception e) {
            showNote(Ui.t("Не удалось открыть выбор файлов: ", "Could not open the file picker: ") + e.getMessage());
        }
    }

    private void chooseResourceFolder() {
        Intent pick = new Intent(Intent.ACTION_OPEN_DOCUMENT_TREE);
        pick.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION | Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION);
        try { startActivityForResult(pick, PICK_RESOURCE_FOLDER); }
        catch (Exception e) { showNote("Could not open folder picker: " + e.getMessage()); }
    }

    @Override
    protected void onActivityResult(int request, int result, Intent data) {
        super.onActivityResult(request, result, data);
        if (request == PICK_RESOURCE_FOLDER && result == RESULT_OK && data != null && data.getData() != null) {
            importResourceFolder(data.getData(), data.getFlags());
            return;
        }
        if (request != PICK_DERIVED || result != RESULT_OK || data == null || data.getData() == null) return;
        Uri uri = data.getData();
        File partial = new File(home, "horizon-derived.zip.part");
        File target = new File(home, "horizon-derived.zip");
        try (InputStream in = getContentResolver().openInputStream(uri);
             FileOutputStream out = new FileOutputStream(partial, false)) {
            if (in == null) throw new java.io.IOException("The selected file could not be opened");
            byte[] first = new byte[2];
            int n = in.read(first);
            if (n != 2 || first[0] != 80 || first[1] != 75) {
                throw new java.io.IOException("The selected file is not a ZIP archive");
            }
            out.write(first);
            byte[] buffer = new byte[65536];
            int count;
            while ((count = in.read(buffer)) != -1) out.write(buffer, 0, count);
            out.flush();
            if (target.exists() && !target.delete()) throw new java.io.IOException("Could not replace the old data file");
            if (!partial.renameTo(target)) throw new java.io.IOException("Could not save the data file");
            showNote(Ui.t("Данные Horizon импортированы. Начинаю подготовку игры…", "Horizon data imported. Starting game setup…"));
            begin();
        } catch (Exception e) {
            partial.delete();
            showNote(Ui.t("Не удалось импортировать файл: ", "Could not import that file: ") + e.getMessage());
        }
    }


    private void importResourceFolder(Uri tree, int flags) {
        try {
            getContentResolver().takePersistableUriPermission(tree,
                    flags & (Intent.FLAG_GRANT_READ_URI_PERMISSION | Intent.FLAG_GRANT_WRITE_URI_PERMISSION));
            String rootId = DocumentsContract.getTreeDocumentId(tree);
            Uri root = DocumentsContract.buildDocumentUriUsingTree(tree, rootId);
            Uri source = root;
            Uri resources = findChild(tree, rootId, "resources", true);
            if (resources != null) source = resources;
            if (findChild(tree, DocumentsContract.getDocumentId(source), "horizon-resources.json", false) == null
                    || findChild(tree, DocumentsContract.getDocumentId(source), "facts.json", false) == null) {
                throw new java.io.IOException("Selected folder must contain resources/horizon-resources.json and resources/facts.json");
            }
            File temp = new File(home, "resources.importing");
            File target = new File(home, "resources");
            deleteTree(temp);
            if (!temp.mkdirs() && !temp.isDirectory()) throw new java.io.IOException("Could not create import folder");
            copyDocumentChildren(tree, source, temp);
            if (!new File(temp, "horizon-resources.json").isFile() || !new File(temp, "facts.json").isFile()
                    || new File(temp, ".horizon-setup-incomplete").exists())
                throw new java.io.IOException("The selected folder is incomplete or still being prepared");
            File old = new File(home, "resources.previous");
            deleteTree(old);
            if (target.exists() && !target.renameTo(old)) throw new java.io.IOException("Could not replace existing resources");
            if (!temp.renameTo(target)) {
                if (old.exists()) old.renameTo(target);
                throw new java.io.IOException("Could not finish installing imported resources");
            }
            if (nativeReady(home) != 1) {
                deleteTree(target);
                if (old.exists()) old.renameTo(target);
                throw new java.io.IOException("The imported resources failed Horizon's readiness check; the previous files were restored");
            }
            deleteTree(old);
            showNote("Prepared game files imported. Starting HorizonCraft VR…");
            launch();
        } catch (Exception e) {
            showNote("Folder import failed: " + e.getMessage());
        }
    }

    private Uri findChild(Uri tree, String parentId, String name, boolean directory) throws Exception {
        Uri children = DocumentsContract.buildChildDocumentsUriUsingTree(tree, parentId);
        String[] columns = { DocumentsContract.Document.COLUMN_DOCUMENT_ID,
                DocumentsContract.Document.COLUMN_DISPLAY_NAME, DocumentsContract.Document.COLUMN_MIME_TYPE };
        try (Cursor cursor = getContentResolver().query(children, columns, null, null, null)) {
            if (cursor == null) return null;
            while (cursor.moveToNext()) {
                if (name.equals(cursor.getString(1))) {
                    boolean isDir = DocumentsContract.Document.MIME_TYPE_DIR.equals(cursor.getString(2));
                    if (isDir == directory)
                        return DocumentsContract.buildDocumentUriUsingTree(tree, cursor.getString(0));
                }
            }
        }
        return null;
    }

    private void copyDocumentChildren(Uri tree, Uri directory, File destination) throws Exception {
        String parentId = DocumentsContract.getDocumentId(directory);
        Uri children = DocumentsContract.buildChildDocumentsUriUsingTree(tree, parentId);
        String[] columns = { DocumentsContract.Document.COLUMN_DOCUMENT_ID,
                DocumentsContract.Document.COLUMN_DISPLAY_NAME, DocumentsContract.Document.COLUMN_MIME_TYPE };
        try (Cursor cursor = getContentResolver().query(children, columns, null, null, null)) {
            if (cursor == null) throw new java.io.IOException("Could not read selected folder");
            while (cursor.moveToNext()) {
                String id = cursor.getString(0);
                String name = cursor.getString(1);
                if (name == null || name.isEmpty() || name.equals(".") || name.equals("..")
                        || name.contains("/") || name.contains("\\\\") || name.contains(":")) continue;
                Uri child = DocumentsContract.buildDocumentUriUsingTree(tree, id);
                File out = new File(destination, name);
                if (DocumentsContract.Document.MIME_TYPE_DIR.equals(cursor.getString(2))) {
                    if (!out.mkdirs() && !out.isDirectory()) throw new java.io.IOException("Could not create " + name);
                    copyDocumentChildren(tree, child, out);
                } else {
                    try (InputStream in = getContentResolver().openInputStream(child);
                         FileOutputStream stream = new FileOutputStream(out)) {
                        if (in == null) throw new java.io.IOException("Could not read " + name);
                        byte[] buffer = new byte[65536];
                        int count;
                        while ((count = in.read(buffer)) != -1) stream.write(buffer, 0, count);
                    }
                }
            }
        }
    }

    private static void deleteTree(File file) {
        if (file.isDirectory()) {
            File[] children = file.listFiles();
            if (children != null) for (File child : children) deleteTree(child);
        }
        if (file.exists()) file.delete();
    }

    private void showNote(String s) {
        note.setText(s);
        note.setVisibility(View.VISIBLE);
    }

    public void onClick(View v) {
        if (v == profile) {
            startActivity(new Intent(this, ProfileActivity.class));
        } else {
            confirm();
        }
    }

    public void onClick(DialogInterface d, int w) {
        begin();
    }

    private void confirm() {
        StatFs fs = new StatFs(home);
        if (fs.getAvailableBytes() < NEED_BYTES) {
            showNote(Ui.t("Мало места. Нужно около 1,5 ГБ, свободно ", "Not enough space. About 1.5 GB is needed, free: ")
                    + (fs.getAvailableBytes() >> 20) + Ui.t(" МБ.", " MB."));
            return;
        }
        ConnectivityManager cm = (ConnectivityManager) getSystemService(Context.CONNECTIVITY_SERVICE);
        if (cm != null && cm.isActiveNetworkMetered()) {
            new AlertDialog.Builder(this)
                    .setTitle(Ui.t("Мобильный интернет", "Mobile data"))
                    .setMessage(Ui.t("Вы не подключены к Wi-Fi. Скачать около 700 МБ через мобильную сеть?",
                            "You are not on Wi-Fi. Download about 700 MB over mobile data?"))
                    .setPositiveButton(Ui.t("Скачать", "Download"), this)
                    .setNegativeButton(Ui.t("Отмена", "Cancel"), null)
                    .show();
        } else {
            begin();
        }
    }

    private void begin() {
        Intent service = new Intent(this, SetupService.class);
        service.putExtra("home", home);
        service.putExtra("url", nativeDefaultUrl());
        if (android.os.Build.VERSION.SDK_INT >= 26) {
            startForegroundService(service);
        } else {
            startService(service);
        }
        running();
    }

    private void running() {
        getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        button.setEnabled(false);
        button.setAlpha(0.5f);
        bar.setVisibility(View.VISIBLE);
        if (haveDerived()) note.setVisibility(View.GONE);
        lastBytes = -1;
        handler.removeCallbacks(this);
        handler.post(this);
    }

    static String stageName(String s) {
        if (s.equals("version") || s.equals("index")) return Ui.t("Подготовка", "Preparing");
        if (s.equals("client")) return Ui.t("Скачивание игры", "Downloading the game");
        if (s.equals("extract")) return Ui.t("Распаковка", "Unpacking");
        if (s.equals("assets")) return Ui.t("Звуки, шрифты и языки", "Sounds, fonts and languages");
        if (s.equals("derived")) return Ui.t("Данные Horizon", "Horizon data");
        if (s.equals("java")) return Ui.t("Java", "Setting up Java");
        if (s.equals("libraries")) return Ui.t("Библиотеки игры", "Game libraries");
        if (s.equals("prepare")) return Ui.t("Данные Horizon (несколько минут)", "Making the Horizon data (a few minutes)");
        if (s.equals("done")) return Ui.t("Готово", "Ready");
        return Ui.t("Подготовка", "Preparing");
    }

    /** A message a player can act on, from the native error text. */
    static String friendlyError(String raw) {
        // Judge the error, not its link: a timeout on .../derived.zip is not a damaged pack.
        String e = raw.replaceAll("https?://\\S+", "");
        if (e.contains("No space") || e.contains("ENOSPC")) {
            return Ui.t("Закончилось место на телефоне.", "The phone ran out of space.");
        }
        if (e.startsWith("No derived pack")) {
            return Ui.t("Не найден пакет данных Horizon. Положите horizon-derived.zip в папку игры и нажмите «Повторить».",
                    "The Horizon data pack was not found. Put horizon-derived.zip in the game folder and tap Retry.");
        }
        if (e.contains("status code 404") || e.contains("status code 410")) {
            return Ui.t("Файл на сервере не найден (404). Ссылка в этой сборке устарела: обновите Horizon.",
                    "A file is missing on the server (404). This build's link is out of date: update Horizon.");
        }
        if (e.contains("status code 403") || e.contains("status code 429")) {
            return Ui.t("Сервер не отдал файл (доступ ограничен). Подождите пару минут или смените сеть (VPN/мобильный интернет).",
                    "The server refused the file. Wait a few minutes or switch networks (VPN or mobile data).");
        }
        if (e.contains("status code 5")) {
            return Ui.t("Сервер загрузки временно недоступен. Попробуйте позже.", "The download server is down for now. Try again later.");
        }
        if (e.contains("certificate") || e.contains("TLS") || e.contains("tls")) {
            return Ui.t("Защищённое соединение не установилось. Проверьте дату и время на телефоне или смените сеть.",
                    "A secure connection failed. Check the phone's date and time, or switch networks.");
        }
        if (e.contains("zip") || e.contains("Zip") || e.contains("archive")) {
            return Ui.t("Пакет данных повреждён. Удалите horizon-derived.zip из папки игры и нажмите «Повторить».",
                    "The data pack is damaged. Delete horizon-derived.zip from the game folder and tap Retry.");
        }
        if (e.contains("SHA-1")) {
            return Ui.t("Файл скачался с ошибкой. Нажмите «Повторить».", "A file arrived damaged. Tap Retry.");
        }
        if (e.contains("Dns") || e.contains("onnect") || e.contains("timed out") || e.contains("Network")) {
            return Ui.t("Нет связи с сервером. Проверьте интернет и нажмите «Повторить».",
                    "Could not reach the server. Check the connection and tap Retry.");
        }
        return Ui.t("Что-то пошло не так. Нажмите «Повторить», загрузка продолжится с того же места.",
                "Something went wrong. Tap Retry, the download continues where it stopped.");
    }

    public void run() {
        String[] p = nativeStatus().split("\t", -1);
        if (p.length < 7) {
            handler.postDelayed(this, 300);
            return;
        }
        long files = Long.parseLong(p[1]), filesTotal = Long.parseLong(p[2]);
        long bytes = Long.parseLong(p[3]), bytesTotal = Long.parseLong(p[4]);
        long now = SystemClock.elapsedRealtime();
        if (lastBytes >= 0 && now > lastTime && bytes >= lastBytes) {
            double s = (bytes - lastBytes) * 1000.0 / (now - lastTime);
            speed = speed == 0 ? s : speed * 0.8 + s * 0.2;
        }
        lastBytes = bytes;
        lastTime = now;
        int permille = 0;
        String line = "";
        if (bytesTotal > 0) {
            permille = (int) (1000 * bytes / Math.max(1, bytesTotal));
            line = (bytes >> 20) + " / " + (bytesTotal >> 20) + Ui.t(" МБ", " MB");
            if (speed > 1024) line += "  ·  " + String.format(java.util.Locale.ROOT, "%.1f", speed / 1048576) + Ui.t(" МБ/с", " MB/s");
        } else if (filesTotal > 0) {
            permille = (int) (1000 * files / Math.max(1, filesTotal));
            line = files + " / " + filesTotal + Ui.t(" файлов", " files");
        }
        bar.set(permille);
        stage.setText(stageName(p[0]) + "  " + (permille / 10) + "%");
        detail.setText(line);
        if (p[5].equals("done")) {
            getWindow().clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
            launch();
            return;
        }
        if (p[5].equals("error")) {
            getWindow().clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
            stage.setText(Ui.t("Загрузка остановилась", "The download stopped"));
            detail.setText("");
            failures++;
            lastError = p[6];
            String raw = p[6].replaceAll("https?://\\S+", "").trim();
            if (raw.length() > 160) raw = raw.substring(0, 160) + "…";
            showNote(friendlyError(p[6]) + (failures >= 2 && !raw.isEmpty() ? "\n\n" + Ui.t("Подробно: ", "Details: ") + raw : ""));
            if (failures >= 3) copyError.setVisibility(View.VISIBLE);
            button.setText(Ui.t("Повторить", "Retry") + (failures > 1 ? " (" + failures + ")" : ""));
            button.setEnabled(true);
            button.setAlpha(1f);
            return;
        }
        handler.postDelayed(this, 500);
    }

    private String version() {
        try {
            return getPackageManager().getPackageInfo(getPackageName(), 0).versionName;
        } catch (Exception e) {
            return "?";
        }
    }

    /** The game files are ready: the launcher (nick, skin, account, settings, Play). */
    private void launch() {
        startActivity(new Intent(this, ProfileActivity.class));
        finish();
    }

    @Override
    protected void onDestroy() {
        handler.removeCallbacks(this);
        super.onDestroy();
    }
}
