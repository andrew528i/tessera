package dev.panzer.tessera;

import android.app.Activity;
import android.os.Bundle;
import android.text.Editable;
import android.text.InputType;
import android.text.TextWatcher;
import android.view.View;
import android.widget.AdapterView;
import android.widget.ArrayAdapter;
import android.widget.EditText;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.Spinner;
import android.widget.TextView;

public class CheckoutActivity extends Activity {
    private static final String[] COUNTRIES = { "Germany", "Armenia" };
    private static final String[] CODES = { "+49", "+374" };

    private int rebuilt = 0;

    private TextView echo;
    private EditText number;
    private EditText expiry;
    private EditText cvc;
    private Spinner country;
    private EditText first;
    private EditText last;
    private Spinner code;
    private EditText phone;
    private EditText city;

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        render(0);
    }

    private void render(int chosen) {
        LinearLayout layout = new LinearLayout(this);
        layout.setOrientation(LinearLayout.VERTICAL);
        layout.setPadding(48, 300, 48, 48);
        echo = new TextView(this);
        layout.addView(echo);
        number = field("Card number", InputType.TYPE_CLASS_NUMBER, View.AUTOFILL_HINT_CREDIT_CARD_NUMBER);
        expiry = field("MM/YY", InputType.TYPE_CLASS_DATETIME, View.AUTOFILL_HINT_CREDIT_CARD_EXPIRATION_DATE);
        cvc = field("CVV", InputType.TYPE_CLASS_NUMBER | InputType.TYPE_NUMBER_VARIATION_PASSWORD, View.AUTOFILL_HINT_CREDIT_CARD_SECURITY_CODE);
        layout.addView(number);
        layout.addView(expiry);
        layout.addView(cvc);
        layout.addView(label("Billing address"));
        country = spinner("Country", COUNTRIES, chosen);
        layout.addView(country);
        first = field("First name", InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_PERSON_NAME, null);
        layout.addView(first);
        last = field("Last name", InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_PERSON_NAME, null);
        layout.addView(last);
        code = spinner("Country code", CODES, 0);
        layout.addView(code);
        phone = field("Phone number", InputType.TYPE_CLASS_PHONE, null);
        layout.addView(phone);
        city = field("City", InputType.TYPE_CLASS_TEXT, null);
        layout.addView(city);
        country.setOnItemSelectedListener(new AdapterView.OnItemSelectedListener() {
            @Override
            public void onItemSelected(AdapterView<?> parent, View view, int position, long id) {
                if (position != chosen) {
                    rebuilt += 1;
                    render(position);
                }
                show();
            }

            @Override
            public void onNothingSelected(AdapterView<?> parent) {
            }
        });
        code.setOnItemSelectedListener(new AdapterView.OnItemSelectedListener() {
            @Override
            public void onItemSelected(AdapterView<?> parent, View view, int position, long id) {
                show();
            }

            @Override
            public void onNothingSelected(AdapterView<?> parent) {
            }
        });
        ScrollView holder = new ScrollView(this);
        holder.addView(layout);
        setContentView(holder);
        show();
    }

    private EditText field(String hint, int type, String autofill) {
        EditText field = new EditText(this);
        if (hint != null) field.setHint(hint);
        field.setInputType(type);
        if (autofill != null) field.setAutofillHints(autofill);
        field.addTextChangedListener(new TextWatcher() {
            @Override
            public void beforeTextChanged(CharSequence text, int start, int count, int after) {
            }

            @Override
            public void onTextChanged(CharSequence text, int start, int before, int count) {
            }

            @Override
            public void afterTextChanged(Editable text) {
                show();
            }
        });
        return field;
    }

    private TextView label(String text) {
        TextView label = new TextView(this);
        label.setText(text);
        return label;
    }

    private Spinner spinner(String description, String[] items, int selected) {
        Spinner spinner = new Spinner(this, Spinner.MODE_DROPDOWN);
        spinner.setContentDescription(description);
        ArrayAdapter<String> adapter = new ArrayAdapter<>(this, android.R.layout.simple_spinner_item, items);
        adapter.setAutofillOptions(items);
        spinner.setAdapter(adapter);
        spinner.setSelection(selected, false);
        return spinner;
    }

    private void show() {
        if (echo == null || number == null || city == null) return;
        echo.setText("checkout: " + number.getText() + "|" + expiry.getText() + "|" + cvc.getText() + "|" + country.getSelectedItem() + "|" + first.getText() + "|" + last.getText()
            + "|" + code.getSelectedItem() + "|" + phone.getText() + "|" + city.getText() + " rebuilt=" + rebuilt);
    }
}
