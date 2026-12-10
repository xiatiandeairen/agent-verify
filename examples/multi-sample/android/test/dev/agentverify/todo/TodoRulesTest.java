package dev.agentverify.todo;

import static org.junit.Assert.assertEquals;

import java.io.File;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;
import org.junit.After;
import org.junit.Before;
import org.junit.Test;

/** Unit tests for the list rules in TodoList. */
public class TodoRulesTest {
    private File file;
    private TodoList todo;

    @Before public void setUp() throws Exception {
        file = File.createTempFile("todos", ".txt");
        file.delete();
        todo = new TodoList(file);
    }

    @After public void tearDown() {
        file.delete();
    }

    static List<String> titles(List<TodoList.Item> items) {
        List<String> out = new ArrayList<>();
        for (TodoList.Item it : items) out.add(it.title);
        return out;
    }

    static List<Boolean> dones(List<TodoList.Item> items) {
        List<Boolean> out = new ArrayList<>();
        for (TodoList.Item it : items) out.add(it.done);
        return out;
    }

    private void add(String... titles) {
        for (String t : titles) todo.add(t);
    }

    // R1
    @Test public void R1_addAppendsOpenItems() {
        add("milk", "bread");
        assertEquals(Arrays.asList("milk", "bread"), titles(todo.items()));
        assertEquals(Arrays.asList(false, false), dones(todo.items()));
    }

    // R2
    @Test public void R2_titleIsTrimmed() {
        add("  milk  ");
        assertEquals(Arrays.asList("milk"), titles(todo.items()));
    }

    // R3
    @Test public void R3_blankInputIsNotAdded() {
        add("milk", "", "   ");
        assertEquals(Arrays.asList("milk"), titles(todo.items()));
    }

    // R4, R5
    @Test public void R4_R5_doneThenUndo() {
        add("milk");
        todo.toggle(0);
        assertEquals(Arrays.asList(true), dones(todo.items()));
        todo.toggle(0);
        assertEquals(Arrays.asList(false), dones(todo.items()));
    }

    // R6
    @Test public void R6_openCountSkipsDoneItems() {
        add("a", "b", "c");
        todo.toggle(2);
        assertEquals(2, todo.openCount());
        todo.toggle(0);
        assertEquals(1, todo.openCount());
    }

    // R9
    @Test public void R9_clearDoneKeepsOpenItems() {
        add("a", "b", "c");
        todo.toggle(0);
        todo.toggle(2);
        todo.clearDone();
        assertEquals(Arrays.asList("b"), titles(todo.items()));
        assertEquals(Arrays.asList(false), dones(todo.items()));
    }

    // R10
    @Test public void R10_openOnlyFilter() {
        add("a", "b");
        todo.toggle(1);
        assertEquals(Arrays.asList("a"), titles(todo.visible(true)));
        assertEquals(Arrays.asList("a", "b"), titles(todo.visible(false)));
    }
}
