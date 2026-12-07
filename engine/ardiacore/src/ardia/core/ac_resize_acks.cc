// Copyright 2026 Ardia. Apache-2.0.

#include "ardia/core/ac_resize_acks.h"

#include <utility>

#include "base/scoped_observation.h"
#include "content/public/browser/render_frame_host.h"
#include "content/public/browser/render_widget_host.h"
#include "content/public/browser/render_widget_host_observer.h"
#include "content/public/browser/web_contents.h"
#include "content/public/browser/web_contents_observer.h"
#include "content/public/browser/web_contents_user_data.h"

namespace ardiacore {
namespace {

class ResizeAckWatch : public content::WebContentsObserver,
                       public content::RenderWidgetHostObserver,
                       public content::WebContentsUserData<ResizeAckWatch> {
 public:
  ResizeAckWatch(const ResizeAckWatch&) = delete;
  ResizeAckWatch& operator=(const ResizeAckWatch&) = delete;
  ~ResizeAckWatch() override = default;

  void PrimaryMainFrameWasResized(bool width_changed) override {
    if (!width_changed) {
      return;
    }
    content::RenderFrameHost* frame = web_contents()->GetPrimaryMainFrame();
    content::RenderWidgetHost* widget = frame ? frame->GetRenderWidgetHost() : nullptr;
    if (!widget) {
      return;
    }
    if (!observation_.IsObservingSource(widget)) {
      observation_.Reset();
      observation_.Observe(widget);
    }
    sent_at_ = base::TimeTicks::Now();
  }

  void RenderWidgetHostDidUpdateVisualProperties(content::RenderWidgetHost*) override {
    if (sent_at_.is_null()) {
      return;
    }
    const base::TimeDelta latency = base::TimeTicks::Now() - std::exchange(sent_at_, base::TimeTicks());
    acked_.Run(latency);
  }

  void RenderWidgetHostDestroyed(content::RenderWidgetHost*) override {
    observation_.Reset();
    sent_at_ = base::TimeTicks();
  }

 private:
  friend class content::WebContentsUserData<ResizeAckWatch>;

  ResizeAckWatch(content::WebContents* contents, ResizeAcked acked)
      : content::WebContentsObserver(contents),
        content::WebContentsUserData<ResizeAckWatch>(*contents),
        acked_(std::move(acked)) {}

  ResizeAcked acked_;
  base::TimeTicks sent_at_;
  base::ScopedObservation<content::RenderWidgetHost, content::RenderWidgetHostObserver>
      observation_{this};

  WEB_CONTENTS_USER_DATA_KEY_DECL();
};

WEB_CONTENTS_USER_DATA_KEY_IMPL(ResizeAckWatch);

}

void WatchResizeAcks(content::WebContents* contents, ResizeAcked acked) {
  ResizeAckWatch::CreateForWebContents(contents, std::move(acked));
}

}
