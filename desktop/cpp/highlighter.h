#pragma once

#include <QtCore/QString>
#include <QtQuick/QQuickTextDocument>

namespace tessera {

void highlightMarkdown(QQuickTextDocument* document, const QString& colors);

}
