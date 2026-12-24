#include "highlighter.h"

#include <QtCore/QByteArray>
#include <QtCore/QCoreApplication>
#include <QtCore/QHashFunctions>
#include <QtCore/QJsonArray>
#include <QtCore/QJsonDocument>
#include <QtCore/QJsonObject>
#include <QtCore/QMetaObject>
#include <QtGui/QColor>
#include <QtGui/QFont>
#include <QtGui/QGuiApplication>
#include <QtGui/QSyntaxHighlighter>
#include <QtGui/QTextBlock>
#include <QtGui/QTextCharFormat>
#include <QtGui/QTextCursor>
#include <QtGui/QTextDocument>
#include <QtGui/QTextLayout>
#include <algorithm>
#include <array>
#include <vector>
#include "tessera-desktop/src/native.cxxqt.h"

namespace tessera {

namespace {

enum Style { Marker, Heading, Bold, Italic, Strike, Code, Link, Url, Task, Rule, Quote, TableHeader, StyleCount };

struct Span {
    int style;
    int start;
    int end;
};

const QString highlighterName = QStringLiteral("tesseraMarkdownHighlighter");

class MarkdownHighlighter : public QSyntaxHighlighter {
public:
    explicit MarkdownHighlighter(QTextDocument* document)
        : QSyntaxHighlighter(static_cast<QObject*>(document))
    {
        setObjectName(highlighterName);
        connect(document, &QTextDocument::contentsChange, this, [this] {
            stale = true;
            if (!pending) {
                pending = true;
                QMetaObject::invokeMethod(this, [this] { refresh(); }, Qt::QueuedConnection);
            }
        });
        setDocument(document);
    }

    void setColors(const QJsonObject& colors)
    {
        const QColor link(colors.value(QStringLiteral("link")).toString());
        const QColor muted(colors.value(QStringLiteral("muted")).toString());
        formats.fill(QTextCharFormat());
        formats[Marker].setForeground(QColor(colors.value(QStringLiteral("marker")).toString()));
        formats[Heading].setFontWeight(QFont::DemiBold);
        formats[Bold].setFontWeight(QFont::Bold);
        formats[Italic].setFontItalic(true);
        formats[Strike].setFontStrikeOut(true);
        formats[Code].setFontFamilies({ QStringLiteral("monospace") });
        formats[Code].setFontFixedPitch(true);
        formats[Code].setBackground(QColor(colors.value(QStringLiteral("code")).toString()));
        formats[Link].setForeground(link);
        formats[Link].setFontUnderline(true);
        formats[Url].setForeground(muted);
        formats[Task].setForeground(link);
        formats[Task].setFontWeight(QFont::DemiBold);
        formats[Rule].setForeground(QColor(colors.value(QStringLiteral("rule")).toString()));
        formats[Quote].setForeground(muted);
        formats[TableHeader].setFontWeight(QFont::DemiBold);
        rehighlight();
    }

protected:
    void highlightBlock(const QString& text) override
    {
        update();
        const int start = currentBlock().position();
        const int end = start + text.length();
        for (auto span = first(start); span != spans.end() && span->start < end; ++span) {
            const int to = std::min(span->end, end) - start;
            for (int at = span->start - start; at < to; ++at) {
                QTextCharFormat merged = format(at);
                merged.merge(formats[span->style]);
                setFormat(at, 1, merged);
            }
        }
        setCurrentBlockState(stateOf(start, end));
    }

private:
    std::array<QTextCharFormat, StyleCount> formats;
    std::vector<Span> spans;
    bool stale = true;
    bool pending = false;

    void update()
    {
        if (!stale) {
            return;
        }
        stale = false;
        const rust::Vec<std::int32_t> flat = markdown_highlights(document()->toPlainText());
        spans.clear();
        spans.reserve(flat.size() / 3);
        for (std::size_t index = 0; index + 2 < flat.size(); index += 3) {
            spans.push_back({ flat[index], flat[index + 1], flat[index + 2] });
        }
    }

    std::vector<Span>::const_iterator first(int start) const
    {
        return std::lower_bound(spans.begin(), spans.end(), start, [](const Span& span, int position) { return span.start < position; });
    }

    int stateOf(int start, int end) const
    {
        size_t hash = 0;
        for (auto span = first(start); span != spans.end() && span->start < end; ++span) {
            hash = qHashMulti(hash, span->style, span->start - start, std::min(span->end, end) - start);
        }
        return static_cast<int>(hash & 0x7fffffff);
    }

    void refresh()
    {
        pending = false;
        update();
        for (QTextBlock block = document()->begin(); block.isValid(); block = block.next()) {
            if (block.userState() != stateOf(block.position(), block.position() + block.length() - 1)) {
                rehighlightBlock(block);
            }
        }
    }
};

MarkdownHighlighter* highlighterOf(QTextDocument* document)
{
    return static_cast<MarkdownHighlighter*>(document->findChild<QSyntaxHighlighter*>(highlighterName, Qt::FindDirectChildrenOnly));
}

void apply(QTextDocument* document, const QString& colors)
{
    MarkdownHighlighter* highlighter = highlighterOf(document);
    if (colors.isEmpty()) {
        delete highlighter;
        return;
    }
    if (!highlighter) {
        highlighter = new MarkdownHighlighter(document);
    }
    highlighter->setColors(QJsonDocument::fromJson(colors.toUtf8()).object());
}

}

void highlightMarkdown(QQuickTextDocument* document, const QString& colors)
{
    if (document && document->textDocument()) {
        apply(document->textDocument(), colors);
    }
}

}

extern "C" const char* tesseraDescribeMarkdownFormats(const char* text, int at, const char* inserted)
{
    static int argc = 1;
    static char name[] = "tessera-desktop-test";
    static char* argv[] = { name, nullptr };
    if (!QCoreApplication::instance()) {
        new QGuiApplication(argc, argv);
    }
    static QByteArray described;
    QTextDocument document;
    document.setPlainText(QString::fromUtf8(text));
    document.documentLayout();
    tessera::apply(&document, QStringLiteral(R"({"marker":"#9bb0c9","link":"#3d8bfd","muted":"#8c919a","rule":"#666c76","code":"#23272c"})"));
    QCoreApplication::processEvents();
    if (inserted[0] != '\0') {
        QTextCursor cursor(&document);
        cursor.setPosition(at);
        cursor.insertText(QString::fromUtf8(inserted));
        QCoreApplication::processEvents();
    }
    QJsonArray ranges;
    for (QTextBlock block = document.begin(); block.isValid(); block = block.next()) {
        for (const QTextLayout::FormatRange& range : block.layout()->formats()) {
            const QTextCharFormat& format = range.format;
            ranges.append(QJsonObject {
                { QStringLiteral("text"), block.text().mid(range.start, range.length) },
                { QStringLiteral("weight"), format.hasProperty(QTextFormat::FontWeight) ? format.fontWeight() : 0 },
                { QStringLiteral("italic"), format.fontItalic() },
                { QStringLiteral("strike"), format.fontStrikeOut() },
                { QStringLiteral("underline"), format.fontUnderline() },
                { QStringLiteral("mono"), format.fontFixedPitch() },
                { QStringLiteral("foreground"), format.hasProperty(QTextFormat::ForegroundBrush) ? format.foreground().color().name() : QString() },
                { QStringLiteral("background"), format.hasProperty(QTextFormat::BackgroundBrush) ? format.background().color().name() : QString() },
            });
        }
    }
    const QString edited = document.toPlainText();
    document.undo();
    const QString undone = document.toPlainText();
    tessera::apply(&document, QString());
    bool cleared = true;
    for (QTextBlock block = document.begin(); block.isValid(); block = block.next()) {
        cleared = cleared && block.layout()->formats().isEmpty();
    }
    described = QJsonDocument(QJsonObject {
        { QStringLiteral("text"), edited },
        { QStringLiteral("undone"), undone },
        { QStringLiteral("cleared"), cleared },
        { QStringLiteral("ranges"), ranges },
    }).toJson(QJsonDocument::Compact);
    return described.constData();
}
