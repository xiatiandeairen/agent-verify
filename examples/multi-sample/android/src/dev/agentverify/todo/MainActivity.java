package dev.agentverify.todo;

import android.app.Activity;
import android.graphics.Paint;
import android.os.Bundle;
import android.widget.Button;
import android.widget.CheckBox;
import android.widget.EditText;
import android.widget.LinearLayout;
import android.widget.TextView;
import java.io.File;
import java.util.List;

/** The screen. The list itself is TodoList, kept in files/todos.txt. */
public class MainActivity extends Activity {
    private TodoList todo;
    private CheckBox openOnly;

    @Override protected void onCreate(Bundle state) {
        super.onCreate(state);
        setContentView(R.layout.main);
        todo = new TodoList(new File(getFilesDir(), "todos.txt"));
        openOnly = findViewById(R.id.open_only);
        EditText input = findViewById(R.id.new_item);
        findViewById(R.id.add).setOnClickListener(v -> {
            if (todo.add(input.getText().toString())) {
                input.setText("");
                renderList();
                renderCount();
            }
        });
        openOnly.setOnCheckedChangeListener((v, checked) -> renderList());
        findViewById(R.id.clear_done).setOnClickListener(v -> { todo.clearDone(); renderList(); renderCount(); });
        renderList();
        renderCount();
    }

    private void renderCount() {
        ((TextView) findViewById(R.id.count)).setText(todo.openCount() + " items");
    }

    private void renderList() {
        LinearLayout list = findViewById(R.id.list);
        list.removeAllViews();
        List<TodoList.Item> all = todo.items();
        for (int i = 0; i < all.size(); i++) {
            TodoList.Item it = all.get(i);
            if (openOnly.isChecked() && it.done) continue;
            final int index = i;
            LinearLayout row = (LinearLayout) getLayoutInflater().inflate(R.layout.row, list, false);
            TextView title = row.findViewById(R.id.item_title);
            title.setText(it.title);
            if (it.done) title.setPaintFlags(title.getPaintFlags() | Paint.STRIKE_THRU_TEXT_FLAG);
            Button toggle = row.findViewById(R.id.item_toggle);
            toggle.setText(it.done ? "Undo" : "Done");
            toggle.setOnClickListener(v -> { todo.toggle(index); renderList(); renderCount(); });
            row.findViewById(R.id.item_delete).setOnClickListener(v -> { todo.remove(index); renderList(); renderCount(); });
            list.addView(row);
        }
    }
}
