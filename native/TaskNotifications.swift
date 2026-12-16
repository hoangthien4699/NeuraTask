import AppKit
import UserNotifications

@MainActor private var notificationSelection: String?
@MainActor private var requestedAuthorization = false

private final class TaskNotificationDelegate: NSObject, UNUserNotificationCenterDelegate {
    func userNotificationCenter(
        _ center: UNUserNotificationCenter, willPresent notification: UNNotification,
        withCompletionHandler done: @escaping (UNNotificationPresentationOptions) -> Void
    ) {
        done([.banner, .list])
    }

    func userNotificationCenter(
        _ center: UNUserNotificationCenter, didReceive response: UNNotificationResponse,
        withCompletionHandler done: @escaping () -> Void
    ) {
        if response.actionIdentifier == UNNotificationDefaultActionIdentifier,
           let task = response.notification.request.content.userInfo["task"] as? String {
            DispatchQueue.main.async { notificationSelection = task }
        }
        done()
    }
}

private let taskNotifications = TaskNotificationDelegate()

@MainActor private func notificationCenter() -> UNUserNotificationCenter? {
    guard Bundle.main.bundleURL.pathExtension == "app" else { return nil }
    let center = UNUserNotificationCenter.current()
    center.delegate = taskNotifications
    return center
}

@MainActor @_cdecl("ths_notice_prepare")
public func prepareTaskNotifications(_ ask: Bool) {
    guard let center = notificationCenter(), ask, !requestedAuthorization else { return }
    requestedAuthorization = true
    center.requestAuthorization(options: [.alert]) { _, _ in }
}

@MainActor @_cdecl("ths_notice_post")
public func postTaskNotification(
    _ title: UnsafePointer<CChar>, _ message: UnsafePointer<CChar>, _ task: UnsafePointer<CChar>
) {
    guard let center = notificationCenter() else { return }
    let content = UNMutableNotificationContent()
    content.title = String(cString: title)
    content.body = String(cString: message)
    content.userInfo = ["task": String(cString: task)]
    let request = UNNotificationRequest(identifier: UUID().uuidString, content: content, trigger: nil)
    let diagnostic = CommandLine.arguments.contains("--check-desktop-notification")
    Task { @MainActor in
        do {
            let allowed = try await center.requestAuthorization(options: [.alert])
            if diagnostic { print("NeuraTask notification authorization: \(allowed)") }
            if allowed {
                try await center.add(request)
                if diagnostic {
                    let settings = await center.notificationSettings()
                    print("NeuraTask notification queued, alert setting: \(settings.alertSetting.rawValue), style: \(settings.alertStyle.rawValue)")
                }
            }
        } catch {
            if diagnostic { print("NeuraTask notification error: \(error.localizedDescription)") }
        }
    }
}

@MainActor @_cdecl("ths_notice_take")
public func takeTaskNotification(_ output: UnsafeMutablePointer<UInt8>, _ capacity: Int) -> Int {
    guard let selection = notificationSelection else { return 0 }
    notificationSelection = nil
    let bytes = Array(selection.utf8)
    guard !bytes.isEmpty, bytes.count <= capacity else { return 0 }
    for (index, byte) in bytes.enumerated() { output[index] = byte }
    return bytes.count
}

@MainActor @_cdecl("ths_notice_chime")
public func playTaskNotificationSound() {
    if NSSound(named: NSSound.Name("Glass"))?.play() != true {
        NSSound.beep()
    }
}
