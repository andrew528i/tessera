package dev.panzer.tessera;

import android.inputmethodservice.InputMethodService;

public class PlainKeyboard extends InputMethodService {
    @Override
    public boolean onEvaluateInputViewShown() {
        return false;
    }
}
