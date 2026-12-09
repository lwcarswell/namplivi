#include "editor.h"
#include "host_focus.h"
#include "text.h"

namespace npl {
namespace {
juce::String utf8(const std::string& text) { return juce::String::fromUTF8(text.c_str()); }

class FieldValue final : public juce::AccessibilityTextValueInterface {
public:
    explicit FieldValue(const juce::TextEditor& field) : field(field) {}
    bool isReadOnly() const override { return true; }
    juce::String getCurrentValueAsString() const override { return field.getText(); }
    void setValueAsString(const juce::String&) override {}
private:
    const juce::TextEditor& field;
};

class FieldText final : public juce::AccessibilityTextInterface {
public:
    explicit FieldText(juce::TextEditor& field) : field(field) {}
    bool isDisplayingProtectedText() const override { return false; }
    bool isReadOnly() const override { return true; }
    int getTotalNumCharacters() const override { return field.getText().length(); }
    juce::Range<int> getSelection() const override { return field.getHighlightedRegion(); }
    void setSelection(juce::Range<int> range) override { field.setHighlightedRegion(range); }
    juce::String getText(juce::Range<int> range) const override { return field.getTextInRange(range); }
    void setText(const juce::String&) override {}
    int getTextInsertionOffset() const override { return field.getCaretPosition(); }
    juce::RectangleList<int> getTextBounds(juce::Range<int> range) const override {
        juce::RectangleList<int> bounds;
        for(const auto& r:field.getTextBounds(range))bounds.add(field.localAreaToGlobal(r));
        return bounds;
    }
    int getOffsetAtPoint(juce::Point<int> point) const override { return field.getTextIndexAt(field.getLocalPoint(nullptr,point)); }
private:
    juce::TextEditor& field;
};

class FieldHandler final : public juce::AccessibilityHandler {
public:
    explicit FieldHandler(juce::TextEditor& field)
        : juce::AccessibilityHandler(field,juce::AccessibilityRole::editableText,{},
            {std::make_unique<FieldValue>(field),std::make_unique<FieldText>(field),nullptr,nullptr}) {}
};
}

ReadOnlyField::ReadOnlyField(const juce::String& name) {
    setTitle(name);
    setReadOnly(true);
    // On Tab, JAWS says the name then the text of a field one line high; of a field taller than
    // that, even single-line, it says "multi line" then "Contains text", measured in Reaper. The
    // window keeps the field one line high (`resized`).
    setMultiLine(false);
    setCaretVisible(true);
    setScrollbarsShown(false);
    setWantsKeyboardFocus(true);
}

void ReadOnlyField::show(const juce::String& text) {
    if(text==getText())return;
    setText(text,false);
    if(auto* handler=getAccessibilityHandler())handler->notifyAccessibilityEvent(juce::AccessibilityEvent::valueChanged);
}

std::unique_ptr<juce::AccessibilityHandler> ReadOnlyField::createAccessibilityHandler() { return std::make_unique<FieldHandler>(*this); }

Editor::Editor(Processor& processor)
    : juce::AudioProcessorEditor(processor),state(utf8(tr("State"))),errors(utf8(tr("Errors"))),owner(processor) {
    edit.setButtonText(utf8(tr("Edit in Namplivi")));
    edit.setTitle(edit.getButtonText());
    edit.onClick=[this] {owner.editRequested();};
    addAndMakeVisible(edit);
    addAndMakeVisible(state);
    addChildComponent(errors);
    setTitle("Namplivi");
    setFocusContainerType(FocusContainerType::keyboardFocusContainer);
    // A host gives the focus to the plugin's window, not to a control in it (Reaper's F6 in the FX
    // chain, measured): a focus container that does not want the focus is skipped when the window
    // receives it, and no control would have the keys. Wanting it, the window hands it on.
    setWantsKeyboardFocus(true);
    owner.addChangeListener(this);
    refresh();
    setSize(460,190);
}

Editor::~Editor() { owner.removeChangeListener(this); }

juce::String Editor::stateText(const Status& status) {
    const auto project=status.project.isEmpty() ? utf8(tr("No project loaded.")) : utf8(fill(tr("Project: {0}."),{status.project.toStdString()}));
    return status.link.isEmpty() ? project : project+" "+status.link;
}

juce::String Editor::errorText(const Status& status) {
    juce::StringArray errors;
    for(const auto* error:{&status.error,&status.linkError})if(error->isNotEmpty())errors.add(*error);
    return errors.joinIntoString(" ");
}

void Editor::refresh() {
    const auto status=owner.status();
    state.show(stateText(status));
    const auto error=errorText(status);
    errors.show(error);
    // Hidden, the field is out of Tab and of the screen reader's tree: with nothing to report, a
    // field named Errors would be read as trouble.
    errors.setVisible(error.isNotEmpty());
}

void Editor::changeListenerCallback(juce::ChangeBroadcaster*) { refresh(); }

void Editor::resized() {
    auto area=getLocalBounds().reduced(10);
    edit.setBounds(area.removeFromTop(32).removeFromLeft(220));
    area.removeFromTop(8);
    state.setBounds(area.removeFromTop(32));
    area.removeFromTop(8);
    errors.setBounds(area.removeFromTop(32));
}

void Editor::focusGained(FocusChangeType) { edit.grabKeyboardFocus(); }

bool Editor::keyPressed(const juce::KeyPress& key) {
    if(key.getKeyCode()!=juce::KeyPress::F6Key)return false;
    const auto modifiers=key.getModifiers().withoutMouseButtons();
    if(!modifiers.isAnyModifierKeyDown() || modifiers==juce::ModifierKeys::shiftModifier) {
        // A key the window leaves is posted to the host's window by JUCE: in Reaper, OSARA takes F6
        // there for the selected track's solo. The window keeps it, and hands the focus back to
        // the host's list of plugins when it has one.
        if(auto* peer=getPeer())focusTheHostsPluginList(peer->getNativeHandle());
        return true;
    }
    return false;
}

void Editor::paint(juce::Graphics& g) { g.fillAll(getLookAndFeel().findColour(juce::ResizableWindow::backgroundColourId)); }

}
