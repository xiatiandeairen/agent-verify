package dev.agentverify.todo;

import static org.junit.Assert.assertEquals;

import java.io.File;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;
import org.junit.After;
import org.junit.Before;
import org.junit.Test;

/** Unit tests. Each guards one row of cases.md; the row's id is in the comment and the name. */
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

    // CASE-TODO-1
    @Test public void CASE_TODO_1_addAppendsOpenItems() {
        add("milk", "bread");
        assertEquals(Arrays.asList("milk", "bread"), titles(todo.items()));
        assertEquals(Arrays.asList(false, false), dones(todo.items()));
    }

    // CASE-TODO-2
    @Test public void CASE_TODO_2_titleIsTrimmed() {
        add("  milk  ");
        assertEquals(Arrays.asList("milk"), titles(todo.items()));
    }

    // CASE-TODO-3
    @Test public void CASE_TODO_3_blankInputIsNotAdded() {
        add("milk", "", "   ");
        assertEquals(Arrays.asList("milk"), titles(todo.items()));
    }

    // CASE-TODO-4
    @Test public void CASE_TODO_4_doneThenUndo() {
        add("milk");
        todo.toggle(0);
        assertEquals(Arrays.asList(true), dones(todo.items()));
        todo.toggle(0);
        assertEquals(Arrays.asList(false), dones(todo.items()));
    }

    // CASE-TODO-5
    @Test public void CASE_TODO_5_openCountSkipsDoneItems() {
        add("a", "b", "c");
        todo.toggle(2);
        assertEquals(2, todo.openCount());
        todo.toggle(0);
        assertEquals(1, todo.openCount());
    }

    // CASE-TODO-8
    @Test public void CASE_TODO_8_clearDoneKeepsOpenItems() {
        add("a", "b", "c");
        todo.toggle(0);
        todo.toggle(2);
        todo.clearDone();
        assertEquals(Arrays.asList("b"), titles(todo.items()));
        assertEquals(Arrays.asList(false), dones(todo.items()));
    }

    // CASE-TODO-9
    @Test public void CASE_TODO_9_openOnlyFilter() {
        add("a", "b");
        todo.toggle(1);
        assertEquals(Arrays.asList("a"), titles(todo.visible(true)));
        assertEquals(Arrays.asList("a", "b"), titles(todo.visible(false)));
    }
}
