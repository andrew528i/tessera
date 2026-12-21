import QtQuick

AppDialog {
    id: totpOfferDialog
    required property var main
    objectName: "totpOfferDialog"
    title: main.totpOffer
        ? (main.totpOffer.replace
            ? qsTr("Replace the code for %1 at %2?").arg(main.totpOffer.newAccount || main.totpOffer.username || "").arg(main.totpOffer.title)
            : qsTr("Save the code for %1?").arg(main.totpOffer.title))
        : ""
    message: main.totpOffer
        ? (main.totpOffer.replace
            ? qsTr("The saved code is for %1.").arg(main.totpOffer.oldAccount || main.totpOffer.username || main.totpOffer.title)
            : (main.totpOffer.username || ""))
        : ""
    messageObjectName: "totpOfferMessage"
    acceptText: main.totpOffer && main.totpOffer.replace ? qsTr("Replace") : qsTr("Save")
    rejectText: main.totpOffer && main.totpOffer.replace ? qsTr("Keep the old one") : qsTr("Cancel")
    acceptObjectName: "totpOfferAccept"
    rejectObjectName: "totpOfferReject"
    onAccepted: {
        if (main.totpOffer) {
            main.api.acceptTotpOffer()
        }
        main.totpOffer = null
    }
    onRejected: {
        if (main.totpOffer) {
            main.api.rejectTotpOffer()
        }
        main.totpOffer = null
    }
}
