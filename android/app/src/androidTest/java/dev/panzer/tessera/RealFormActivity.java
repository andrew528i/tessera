package dev.panzer.tessera;

import android.app.Activity;
import android.os.Bundle;
import android.text.InputFilter;
import android.text.InputType;
import android.view.View;
import android.widget.Button;
import android.widget.EditText;
import android.widget.LinearLayout;
import android.widget.TextView;

public class RealFormActivity extends Activity {
    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        LinearLayout layout = new LinearLayout(this);
        layout.setOrientation(LinearLayout.VERTICAL);
        layout.setPadding(48, 900, 48, 48);
        String spec = getIntent().getStringExtra("spec");
        if (spec == null) spec = "";
        for (String token : spec.split("~")) {
            if (token.isEmpty()) continue;
            String[] parts = token.split(":", 2);
            if (parts.length < 2) continue;
            String raw = parts[1].replace("%28", "(").replace("%29", ")").replace("+", " ");
            if (parts[0].equals("t")) {
                TextView text = new TextView(this);
                int id = getResources().getIdentifier(raw, "string", getPackageName());
                if (id != 0) text.setText(id); else text.setText(raw);
                text.setImportantForAutofill(View.IMPORTANT_FOR_AUTOFILL_YES);
                layout.addView(text);
            } else if (parts[0].equals("b")) {
                Button button = new Button(this);
                int id = getResources().getIdentifier(raw, "string", getPackageName());
                if (id != 0) button.setText(id); else button.setText(raw);
                button.setImportantForAutofill(View.IMPORTANT_FOR_AUTOFILL_YES);
                button.setAllCaps(false);
                layout.addView(button);
            } else if (parts[0].equals("f")) {
                EditText field = new EditText(this);
                String input = "text";
                String hints = null;
                String visibility = "visible";
                int max = -1;
                for (String pair : raw.split(",")) {
                    int eq = pair.indexOf('=');
                    if (eq < 0) continue;
                    String key = pair.substring(0, eq);
                    String value = pair.substring(eq + 1);
                    switch (key) {
                        case "hint":
                            field.setHint(value);
                            break;
                        case "label":
                            field.setContentDescription(value);
                            break;
                        case "input":
                            input = value;
                            break;
                        case "hints":
                            hints = value;
                            break;
                        case "max":
                            max = Integer.parseInt(value);
                            break;
                        case "vis":
                            visibility = value;
                            break;
                        case "text":
                            field.setText(value);
                            break;
                        default:
                            break;
                    }
                }
                field.setInputType(inputType(input));
                if (hints != null) {
                    String[] names = hints.split(";");
                    for (int i = 0; i < names.length; i++) if (names[i].equals("~")) names[i] = null;
                    field.setAutofillHints(names);
                }
                if (max > 0) field.setFilters(new InputFilter[] { new InputFilter.LengthFilter(max) });
                if (visibility.equals("gone")) field.setVisibility(View.GONE);
                if (visibility.equals("invisible")) field.setVisibility(View.INVISIBLE);
                layout.addView(field);
            }
        }
        setContentView(layout);
    }

    private static int inputType(String name) {
        switch (name) {
            case "password":
                return InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_PASSWORD;
            case "visiblePassword":
                return InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_VISIBLE_PASSWORD;
            case "email":
                return InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_EMAIL_ADDRESS;
            case "personName":
                return InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_PERSON_NAME;
            case "number":
                return InputType.TYPE_CLASS_NUMBER;
            case "numberPassword":
                return InputType.TYPE_CLASS_NUMBER | InputType.TYPE_NUMBER_VARIATION_PASSWORD;
            case "phone":
                return InputType.TYPE_CLASS_PHONE;
            case "date":
                return InputType.TYPE_CLASS_DATETIME | InputType.TYPE_DATETIME_VARIATION_DATE;
            case "decimal":
                return InputType.TYPE_CLASS_NUMBER | InputType.TYPE_NUMBER_FLAG_DECIMAL;
            case "message":
                return InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_FLAG_MULTI_LINE | InputType.TYPE_TEXT_FLAG_CAP_SENTENCES;
            case "none":
                return 0;
            default:
                return InputType.TYPE_CLASS_TEXT;
        }
    }
}