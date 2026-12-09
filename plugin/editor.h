#pragma once
// The plugin's window: the button that opens the application, the state of the instance, its
// errors when it has some. Every control is named and reached with Tab; the window takes no key of
// its own but F6, which it never passes on to the host.
#include "processor.h"
#include <juce_gui_basics/juce_gui_basics.h>

namespace npl {

// A read-only field of the window. JUCE exposes a read-only text field as static text with no
// value, whose text JAWS reads by no key (Tab says its name alone, Insert+Up "vide"), measured in
// Reaper. This one is a one-line edit field that gives its text as a read-only value, and still as
// text, so that the reader says its name, then its text, and reads it word by word.
class ReadOnlyField final : public juce::TextEditor {
public:
    explicit ReadOnlyField(const juce::String& name);
    // Shows `text`, and tells the screen reader the value changed, which it does not announce.
    void show(const juce::String& text);
    std::unique_ptr<juce::AccessibilityHandler> createAccessibilityHandler() override;
};

class Editor final : public juce::AudioProcessorEditor, private juce::ChangeListener {
public:
    explicit Editor(Processor& processor);
    ~Editor() override;
    void resized() override;
    void paint(juce::Graphics&) override;
    void focusGained(FocusChangeType) override;
    bool keyPressed(const juce::KeyPress&) override;

    juce::TextButton edit;
    ReadOnlyField state,errors;

    // The texts the window shows for a status.
    static juce::String stateText(const Status&);
    static juce::String errorText(const Status&);

private:
    void changeListenerCallback(juce::ChangeBroadcaster*) override;
    void refresh();
    Processor& owner;
};

}
