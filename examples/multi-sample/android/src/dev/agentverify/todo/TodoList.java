package dev.agentverify.todo;

import java.io.File;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;

/**
 * The todo list. Plain Java, no Android classes, so its tests run on the host JVM.
 * It lives in one text file: a first line "v1", then a line per item: "1" or "0" for done, a tab, then the title.
 * Files written before the version line existed are still read.
 */
public final class TodoList {
    public static final class Item {
        public final String title;
        public final boolean done;
        Item(String title, boolean done) { this.title = title; this.done = done; }
    }

    private final File file;
    private final List<Item> items = new ArrayList<>();

    public TodoList(File file) {
        this.file = file;
        load();
    }

    public List<Item> items() {
        return Collections.unmodifiableList(items);
    }

    public int openCount() {
        int open = 0;
        for (Item it : items) if (!it.done) open++;
        return open;
    }

    public List<Item> visible(boolean openOnly) {
        if (!openOnly) return items();
        List<Item> open = new ArrayList<>();
        for (Item it : items) if (!it.done) open.add(it);
        return open;
    }

    /** Returns false when there is nothing to add. */
    public boolean add(String title) {
        String t = title.trim();
        if (t.isEmpty()) return false;
        items.add(new Item(t, false));
        save();
        return true;
    }

    public void toggle(int index) {
        Item it = items.get(index);
        items.set(index, new Item(it.title, !it.done));
        save();
    }

    public void remove(int index) {
        items.remove(index);
        save();
    }

    public void clearDone() {
        items.removeIf(it -> it.done);
        save();
    }

    private void load() {
        if (!file.exists()) return;
        try {
            for (String line : Files.readAllLines(file.toPath(), StandardCharsets.UTF_8)) {
                int tab = line.indexOf('\t');
                if (tab < 0) continue;
                items.add(new Item(line.substring(tab + 1), line.startsWith("1")));
            }
        } catch (IOException e) {
            items.clear();
        }
    }

    private void save() {
        StringBuilder text = new StringBuilder("v1\n");
        for (Item it : items) text.append(it.done ? '1' : '0').append('\t').append(it.title).append('\n');
        try {
            Files.write(file.toPath(), text.toString().getBytes(StandardCharsets.UTF_8));
        } catch (IOException ignored) { }
    }
}
