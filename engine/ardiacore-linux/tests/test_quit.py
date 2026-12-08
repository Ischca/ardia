import os
import pathlib
import shutil
import subprocess
import tempfile
import unittest

from support import VALUES, method as extract

ROOT = pathlib.Path(__file__).resolve().parents[1]
LINUX = ROOT / 'src' / 'ardia' / 'linux'
HOST = (LINUX / 'ac_linux_host.cc').read_text()
APP_HOST = (LINUX / 'ac_linux_app_host.cc').read_text()
BRANCH = '  if (method == "ArdiaShell.quit" || method == "ArdiaShell.downloadsInProgress")'

HARNESS = r'''#include <cassert>
#include <functional>
#include <memory>
#include <string>
#include <vector>
#include "base/values.h"

#define FROM_HERE 0
int exits = 0;
int downloads = 0;
std::vector<std::function<void()>> posted;
namespace chrome { void AttemptExit() { ++exits; } }
struct DownloadCoreService { static int BlockingShutdownCountAllProfiles() { return downloads; } };
namespace base {
template <class> class OnceCallback;
template <class R, class... A> class OnceCallback<R(A...)> {
 public:
  template <class F> OnceCallback(F fn) : fn_(std::move(fn)) {}
  R Run(A... args) && { auto fn = std::move(fn_); return fn(std::forward<A>(args)...); }
 private:
  std::function<R(A...)> fn_;
};
inline std::function<void()> BindOnce(void (*fn)()) { return fn; }
struct SingleThreadTaskRunner {
  static SingleThreadTaskRunner* GetCurrentDefault() { static SingleThreadTaskRunner runner; return &runner; }
  void PostTask(int, std::function<void()> task) { posted.push_back(std::move(task)); }
};
}

enum class AppPhase { kStarting, kRunning };
enum class KeepAliveOrigin { APP_CONTROLLER };
enum class KeepAliveRestartOption { DISABLED };
struct ScopedKeepAlive {
  ScopedKeepAlive(KeepAliveOrigin, KeepAliveRestartOption) {}
};
struct Lifecycle {
  AppPhase phase() const { return AppPhase::kRunning; }
};
Lifecycle TheLifecycle() { return {}; }

struct AppQuitState {
  bool quit_committed_ = true;
  bool restart_on_quit_ = true;
  std::unique_ptr<ScopedKeepAlive> keep_alive_;
  int cancelled = 0;

  void Emit(std::string_view topic, base::DictValue payload) {
    assert(!quit_committed_ && keep_alive_);
    assert(topic == "bridge");
    assert(*payload.FindString("event") == "quitCancelled");
    ++cancelled;
  }

APP_QUIT_METHODS
};

struct Reply { bool called = false; bool ok = false; base::Value value; };

Reply Invoke(const std::string& method, base::ListValue values) {
  Reply reply;
  base::OnceCallback<void(bool, base::Value)> done([&reply](bool ok, base::Value value) {
    reply.called = true; reply.ok = ok; reply.value = std::move(value);
  });
  [&] {
BRANCH
  }();
  return reply;
}

int main() {
  AppQuitState app_quit;
  app_quit.OnClosingAllBrowsers(true);
  assert(app_quit.quit_committed_ && !app_quit.keep_alive_ && app_quit.cancelled == 0);
  app_quit.OnClosingAllBrowsers(true);
  assert(app_quit.restart_on_quit_);
  app_quit.OnClosingAllBrowsers(false);
  assert(!app_quit.restart_on_quit_ && !app_quit.quit_committed_ && app_quit.keep_alive_ && app_quit.cancelled == 1);
  app_quit.OnClosingAllBrowsers(false);
  assert(app_quit.cancelled == 1);

  downloads = 3;
  auto count = Invoke("ArdiaShell.downloadsInProgress", base::ListValue());
  assert(count.called && count.ok && count.value.is_int() && count.value.GetInt() == 3);
  assert(exits == 0 && posted.empty());
  auto refused = Invoke("ArdiaShell.downloadsInProgress", base::ListValue().Append(base::Value("x")));
  assert(refused.called && !refused.ok);
  auto quit = Invoke("ArdiaShell.quit", base::ListValue());
  assert(quit.called && quit.ok && quit.value.is_none());
  assert(exits == 0 && posted.size() == 1);
  posted.front()();
  assert(exits == 1);
  posted.clear();
  auto bad = Invoke("ArdiaShell.quit", base::ListValue().Append(base::Value(true)));
  assert(bad.called && !bad.ok && posted.empty() && exits == 1);
  auto other = Invoke("ArdiaShell.copyText", base::ListValue());
  assert(!other.called && posted.empty());
}
'''


RESTART_HARNESS = r'''#include <cassert>
#include <cstdint>
#include <functional>
#include <memory>
#include <optional>
#include <string>
#include <utility>
#include <vector>
#include "base/values.h"

#define FROM_HERE 0
constexpr int kTerminateCheckInterval = 30;

namespace prefs {
inline constexpr char kRestartLastSessionOnShutdown[] = "restart.last.session";
}
struct PrefService {
  bool restart_last_session = false;
  bool GetBoolean(std::string_view name) const {
    assert(name == prefs::kRestartLastSessionOnShutdown);
    return restart_last_session;
  }
};
struct BrowserProcess {
  PrefService prefs;
  PrefService* local_state() { return &prefs; }
};
BrowserProcess* g_browser_process = nullptr;

namespace browser_shutdown {
bool trying_to_quit = true;
void SetTryingToQuit(bool quitting) {
  trying_to_quit = quitting;
  if (!quitting) g_browser_process->prefs.restart_last_session = false;
}
}

std::vector<std::string> engine_calls;
namespace chrome {
void AttemptRestart() { engine_calls.push_back("restart"); }
void CloseAllBrowsersAndQuit() { engine_calls.push_back("quit"); }
}

struct ChromeDevToolsManagerDelegate {
  static void AllowBrowserToClose() {}
};

enum class AppPhase { kStarting, kRunning };
struct Lifecycle {
  bool OnUiThread() const { return true; }
  bool CanDeliverCallback() const { return true; }
  AppPhase phase() const { return AppPhase::kRunning; }
};
Lifecycle TheLifecycle() { return {}; }

enum class KeepAliveOrigin { APP_CONTROLLER };
enum class KeepAliveRestartOption { DISABLED };
struct ScopedKeepAlive {
  ScopedKeepAlive(KeepAliveOrigin, KeepAliveRestartOption) {}
};

std::string FormatDecimalUint64(uint64_t value) { return std::to_string(value); }

namespace base {
inline std::function<void()> BindOnce(void (*fn)()) { return fn; }
template <class T> std::function<void()> BindOnce(void (T::*fn)(), T* self) {
  return [fn, self] { (self->*fn)(); };
}
template <class T> std::function<void()> BindRepeating(void (T::*fn)(uint64_t), T* self, uint64_t value) {
  return [fn, self, value] { (self->*fn)(value); };
}
struct SingleThreadTaskRunner {
  std::vector<std::function<void()>> posted;
  void PostTask(int, std::function<void()> task) { posted.push_back(std::move(task)); }
  void RunAll() {
    auto tasks = std::move(posted);
    for (auto& task : tasks) task();
  }
};
}

struct Timer {
  bool running = false;
  void Start(int, int, std::function<void()>) { running = true; }
  void Stop() { running = false; }
};

template <class T> struct WeakFactory {
  T* self;
  T* GetWeakPtr() { return self; }
};

struct LinuxAppHost {
  bool ask_before_terminating_ = true;
  bool quit_committed_ = false;
  bool restart_on_quit_ = false;
  uint64_t terminate_attempt_ = 0;
  std::optional<uint64_t> pending_terminate_attempt_;
  Timer terminate_check_timer_;
  base::SingleThreadTaskRunner* ui_task_runner_ = nullptr;
  std::unique_ptr<ScopedKeepAlive> keep_alive_ = std::make_unique<ScopedKeepAlive>(
      KeepAliveOrigin::APP_CONTROLLER, KeepAliveRestartOption::DISABLED);
  WeakFactory<LinuxAppHost> weak_factory_{this};
  std::vector<std::string> bridge_events;

  void CheckTerminateHeld(uint64_t) {}
  void Emit(std::string_view topic, base::DictValue payload) {
    assert(topic == "bridge");
    const std::string* command = payload.FindString("command");
    bridge_events.push_back(command ? *command : *payload.FindString("event"));
  }

RESTART_METHODS
};

std::vector<std::string> Run(bool restart_requested, const std::function<void(LinuxAppHost&)>& between) {
  BrowserProcess browser_process;
  g_browser_process = &browser_process;
  browser_process.prefs.restart_last_session = restart_requested;
  browser_shutdown::trying_to_quit = true;
  engine_calls.clear();
  base::SingleThreadTaskRunner runner;
  LinuxAppHost host;
  host.ui_task_runner_ = &runner;
  assert(host.DeferQuitIfAsked());
  assert(!browser_shutdown::trying_to_quit && !browser_process.prefs.restart_last_session);
  assert(host.bridge_events == std::vector<std::string>{"terminateRequested"});
  between(host);
  host.CommitQuit();
  assert(!host.restart_on_quit_ && !host.terminate_check_timer_.running);
  runner.RunAll();
  assert(!host.keep_alive_);
  g_browser_process = nullptr;
  return engine_calls;
}

int main() {
  const auto nothing = [](LinuxAppHost&) {};
  assert(Run(true, nothing) == std::vector<std::string>{"restart"});
  assert(Run(false, nothing) == std::vector<std::string>{"quit"});
  assert(Run(true, [](LinuxAppHost& host) { host.OnClosingAllBrowsers(false); }) ==
         std::vector<std::string>{"quit"});
  assert(Run(true, [](LinuxAppHost& host) { assert(host.DeferQuitIfAsked()); }) ==
         std::vector<std::string>{"quit"});
  assert(Run(false, [](LinuxAppHost& host) {
    g_browser_process->prefs.restart_last_session = true;
    assert(host.DeferQuitIfAsked());
  }) == std::vector<std::string>{"restart"});

  BrowserProcess browser_process;
  g_browser_process = &browser_process;
  browser_process.prefs.restart_last_session = true;
  LinuxAppHost unasked;
  unasked.ask_before_terminating_ = false;
  assert(!unasked.DeferQuitIfAsked());
  assert(browser_process.prefs.restart_last_session && !unasked.restart_on_quit_);
  g_browser_process = nullptr;
  LinuxAppHost detached;
  assert(!detached.RestartRequested());
}
'''


class QuitRouteTests(unittest.TestCase):
    def test_quit_routes_and_committed_quit_cancellation_run_production_code(self):
        compiler = shutil.which('clang++') or shutil.which('c++')
        self.assertIsNotNone(compiler)
        branch = extract(HOST, BRANCH)
        app_quit_methods = '\n'.join(extract(APP_HOST, signature) for signature in (
            '  void OnClosingAllBrowsers(bool closing)',
            '  void EmitQuitCancelled()',
        ))
        with tempfile.TemporaryDirectory(prefix='ardia-quit-') as directory:
            root = pathlib.Path(directory)
            (root / 'base').mkdir()
            (root / 'base/values.h').write_text(VALUES)
            source = HARNESS.replace('BRANCH', branch).replace('APP_QUIT_METHODS', app_quit_methods)
            (root / 'main.cc').write_text(source)
            binary = root / 'quit'
            built = subprocess.run([compiler, '-std=c++20', '-Wall', '-Werror', '-fsanitize=address,undefined',
                                    '-fno-omit-frame-pointer', '-I', str(root), str(root / 'main.cc'), '-o', str(binary)],
                                   capture_output=True, text=True, timeout=120)
            self.assertEqual(built.returncode, 0, built.stdout + built.stderr)
            ran = subprocess.run([str(binary)], capture_output=True, text=True, timeout=20)
            self.assertEqual(ran.returncode, 0, ran.stdout + ran.stderr)


    def test_a_relaunch_held_for_the_quit_question_still_relaunches_once_the_app_says_quit(self):
        compiler = shutil.which('clang++') or shutil.which('c++')
        self.assertIsNotNone(compiler)
        restart_methods = '\n'.join(extract(APP_HOST, signature) for signature in (
            '  bool DeferQuitIfAsked()',
            '  static bool RestartRequested()',
            '  void OnClosingAllBrowsers(bool closing)',
            '  void EmitQuitCancelled()',
            '  void CommitQuit()',
            '  void ReleaseKeepAliveForQuit()',
        ))
        with tempfile.TemporaryDirectory(prefix='ardia-quit-restart-') as directory:
            root = pathlib.Path(directory)
            (root / 'base').mkdir()
            (root / 'base/values.h').write_text(VALUES)
            (root / 'main.cc').write_text(RESTART_HARNESS.replace('RESTART_METHODS', restart_methods))
            binary = root / 'quit-restart'
            built = subprocess.run([compiler, '-std=c++20', '-Wall', '-Wextra', '-Werror', '-fsanitize=address,undefined',
                                    '-fno-omit-frame-pointer', '-I', str(root), str(root / 'main.cc'), '-o', str(binary)],
                                   capture_output=True, text=True, timeout=120)
            self.assertEqual(built.returncode, 0, built.stdout + built.stderr)
            ran = subprocess.run([str(binary)], capture_output=True, text=True, timeout=20,
                                 env={**os.environ, 'UBSAN_OPTIONS': 'halt_on_error=1'})
            self.assertEqual(ran.returncode, 0, ran.stdout + ran.stderr)

    def test_a_committed_quit_lets_go_of_the_engine_only_after_the_app_call_returns(self):
        commit = extract(APP_HOST, '  void CommitQuit()')
        self.assertNotIn('keep_alive_.reset();\n    ChromeDevToolsManagerDelegate', commit)
        posted = commit[commit.index('if (!ui_task_runner_) {'):]
        self.assertIn('keep_alive_.reset();\n      return;', posted)
        self.assertLess(posted.index('&LinuxAppHost::ReleaseKeepAliveForQuit'), posted.index('&chrome::CloseAllBrowsersAndQuit'))
        self.assertLess(commit.index('Emit("bridge", std::move(will_shut_down));'), commit.index('ReleaseKeepAliveForQuit'))
        self.assertIn('  void ReleaseKeepAliveForQuit() { keep_alive_.reset(); }', APP_HOST)


if __name__ == '__main__':
    unittest.main()
