package dev.panzer.tessera;

import android.app.Activity;
import android.content.Intent;
import android.os.Bundle;
import android.text.Editable;
import android.text.InputFilter;
import android.text.InputType;
import android.text.TextWatcher;
import android.view.View;
import android.view.autofill.AutofillManager;
import android.widget.Button;
import android.widget.EditText;
import android.widget.LinearLayout;
import android.widget.TextView;

public class LoginFormActivity extends Activity {
    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        EditText username = new EditText(this);
        username.setHint("Username");
        username.setAutofillHints(View.AUTOFILL_HINT_USERNAME);
        username.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_EMAIL_ADDRESS);
        EditText password = new EditText(this);
        password.setHint("Password");
        password.setAutofillHints(View.AUTOFILL_HINT_PASSWORD);
        password.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_PASSWORD);
        EditText confirm = new EditText(this);
        confirm.setHint("Repeat password");
        confirm.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_PASSWORD);
        EditText current = new EditText(this);
        current.setHint("Current password");
        current.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_PASSWORD);
        EditText code = new EditText(this);
        code.setHint("Verification code");
        code.setInputType(InputType.TYPE_CLASS_NUMBER);
        String fields = getIntent().getStringExtra("fields");
        if (fields == null) fields = "username,password";
        EditText[] boxes = new EditText[6];
        LinearLayout row = new LinearLayout(this);
        row.setOrientation(LinearLayout.HORIZONTAL);
        for (int index = 0; index < boxes.length; index++) {
            boxes[index] = new EditText(this);
            boxes[index].setInputType(InputType.TYPE_CLASS_NUMBER);
            boxes[index].setFilters(new InputFilter[] { new InputFilter.LengthFilter(1) });
            boxes[index].setContentDescription("Digit " + (index + 1));
            row.addView(boxes[index], new LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1));
        }
        TextView echo = new TextView(this);
        echo.setText("filled: ///");
        TextWatcher watcher = new TextWatcher() {
            @Override
            public void beforeTextChanged(CharSequence text, int start, int count, int after) {
            }

            @Override
            public void onTextChanged(CharSequence text, int start, int before, int count) {
            }

            @Override
            public void afterTextChanged(Editable text) {
                StringBuilder digits = new StringBuilder();
                for (EditText box : boxes) digits.append(box.getText());
                String repeated = confirm.getText().length() > 0 ? "/" + confirm.getText() : "";
                String old = current.getText().length() > 0 ? " current=" + current.getText() : "";
                echo.setText("filled: " + username.getText() + "/" + password.getText() + "/" + code.getText() + "/" + digits + repeated + old);
            }
        };
        username.addTextChangedListener(watcher);
        password.addTextChangedListener(watcher);
        confirm.addTextChangedListener(watcher);
        current.addTextChangedListener(watcher);
        code.addTextChangedListener(watcher);
        for (EditText box : boxes) box.addTextChangedListener(watcher);
        Button submit = new Button(this);
        submit.setText("Sign in");
        submit.setAllCaps(false);
        String next = getIntent().getStringExtra("next");
        boolean morph = fields.contains("morph");
        submit.setOnClickListener(view -> {
            if (morph) {
                username.setText("");
                username.setAutofillHints((String[]) null);
                username.setInputType(InputType.TYPE_CLASS_NUMBER);
                username.setHint("Verification code");
                return;
            }
            getSystemService(AutofillManager.class).commit();
            if (next != null) startActivity(new Intent(this, LoginFormActivity.class).putExtra("fields", next));
        });
        LinearLayout layout = new LinearLayout(this);
        layout.setOrientation(LinearLayout.VERTICAL);
        layout.setPadding(48, 1000, 48, 48);
        if (fields.contains("username")) layout.addView(username);
        if (fields.contains("current")) {
            password.setHint("New password");
            layout.addView(current);
        }
        if (fields.contains("pin")) {
            password.setHint("PIN");
            password.setAutofillHints((String[]) null);
            password.setInputType(InputType.TYPE_CLASS_NUMBER | InputType.TYPE_NUMBER_VARIATION_PASSWORD);
        }
        if (fields.contains("password") || fields.contains("pin")) layout.addView(password);
        if (fields.contains("confirm")) layout.addView(confirm);
        if (fields.contains("code")) layout.addView(code);
        if (fields.contains("boxes")) layout.addView(row);
        layout.addView(submit);
        layout.addView(echo);
        setContentView(layout);
    }
}
