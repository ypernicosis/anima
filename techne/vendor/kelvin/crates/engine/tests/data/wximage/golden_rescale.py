import wx, json, base64, random
app = wx.App(False)
random.seed(7)
cases = []
for (w, h, alpha) in [(5, 3, True), (6, 4, False), (9, 7, True), (40, 30, False), (41, 29, True), (97, 61, False)]:
    img = wx.Image(w, h)
    img.SetData(bytes(random.randrange(256) for _ in range(w * h * 3)))
    if alpha:
        img.SetAlpha(bytes(random.randrange(256) for _ in range(w * h)))
    for (nw, nh) in [(7, 4), (3, 2), (w, h), (12, 9), (2, 11), (w // 2 + 1, h // 2 + 1), (w * 2 // 3, h * 2 // 3), (1, 1), (w // 3 or 1, h // 5 or 1)]:
        r = img.Copy()
        r.Rescale(nw, nh)
        cases.append({
            'w': w, 'h': h,
            'rgb': base64.b64encode(bytes(img.GetData())).decode(),
            'alpha': base64.b64encode(bytes(img.GetAlpha())).decode() if alpha else None,
            'nw': nw, 'nh': nh,
            'out_rgb': base64.b64encode(bytes(r.GetData())).decode(),
            'out_alpha': base64.b64encode(bytes(r.GetAlpha())).decode() if alpha else None,
        })
json.dump(cases, open('crates/engine/tests/data/wximage/golden_rescale.json', 'w'))
print(len(cases))
