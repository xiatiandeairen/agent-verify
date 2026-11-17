package dev.agentverify.todo;

import static org.junit.Assert.assertEquals;

import java.io.File;
import java.util.Arrays;
import org.junit.After;
import org.junit.Before;
import org.junit.Test;

/** Integration tests: a second list reads the same file, as a restart would. */
public class TodoPersistenceTest {
    private File file;

    @Before public void setUp() throws Exception {
        file = File.createTempFile("todos", ".txt");
        file.delete();
    }

    @After public void tearDown() {
        file.delete();
    }

    // CASE-TODO-6
    @Test public void CASE_TODO_6_listAndDoneStateSurviveRestart() {
        TodoList todo = new TodoList(file);
        for (String t : new String[] {"a", "b", "c"}) todo.add(t);
        todo.toggle(1);
        TodoList restarted = new TodoList(file);
        assertEquals(Arrays.asList("a", "b", "c"), TodoRulesTest.titles(restarted.items()));
        assertEquals(Arrays.asList(false, true, false), TodoRulesTest.dones(restarted.items()));
    }

    // CASE-TODO-7
    @Test public void CASE_TODO_7_deletedItemStaysGoneAfterRestart() {
        TodoList todo = new TodoList(file);
        todo.add("a");
        todo.add("b");
        todo.remove(0);
        assertEquals(Arrays.asList("b"), TodoRulesTest.titles(new TodoList(file).items()));
    }
}
